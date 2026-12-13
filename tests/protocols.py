"""Loopback-only protocol interoperability. Run with the packages listed in README."""
import contextlib
import datetime
import ipaddress
import json
import logging
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
from cheroot.wsgi import Server

import boto3
from cryptography import x509
from cryptography.x509.oid import ExtendedKeyUsageOID
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from moto.server import ThreadedMotoServer
from pyftpdlib.authorizers import DummyAuthorizer
from pyftpdlib.handlers import FTPHandler, TLS_FTPHandler
from pyftpdlib.ioloop import IOLoop
from pyftpdlib.servers import FTPServer
from wsgidav.wsgidav_app import WsgiDAVApp

logging.disable(logging.INFO)
HOST = '127.0.0.1'


def certificates(root):
    now = datetime.datetime.now(datetime.timezone.utc)
    issuer = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, 'Elsewhere fixture')])
    ca = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    for name, private, is_ca in [('root', ca, True), ('server', key, False)]:
        subject = issuer if is_ca else x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, HOST)])
        cert = (x509.CertificateBuilder().subject_name(subject).issuer_name(issuer)
                .public_key(private.public_key()).serial_number(x509.random_serial_number())
                .not_valid_before(now - datetime.timedelta(minutes=1))
                .not_valid_after(now + datetime.timedelta(hours=1))
                .add_extension(x509.BasicConstraints(ca=is_ca, path_length=None), critical=True)
                .add_extension(x509.SubjectAlternativeName([x509.IPAddress(ipaddress.ip_address(HOST))]), critical=False))
        if not is_ca:
            cert = cert.add_extension(x509.ExtendedKeyUsage([ExtendedKeyUsageOID.SERVER_AUTH]), critical=False)
        cert = cert.sign(ca, hashes.SHA256())
        (root / f'{name}.pem').write_bytes(cert.public_bytes(serialization.Encoding.PEM))
        if is_ca:
            (root / 'root.der').write_bytes(cert.public_bytes(serialization.Encoding.DER))
    (root / 'key.pem').write_bytes(key.private_bytes(serialization.Encoding.PEM,
                                  serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))


def serve(target):
    threading.Thread(target=target, daemon=True).start()


def ftp(root, tls):
    folder = root / ('ftps' if tls else 'ftp')
    folder.mkdir()
    class Handler(TLS_FTPHandler if tls else FTPHandler):
        authorizer = DummyAuthorizer()
        certfile = str(root / 'server.pem')
        keyfile = str(root / 'key.pem')
        tls_control_required = tls
        tls_data_required = tls
    Handler.authorizer.add_user('alice', 'fixture', str(folder), perm='elradfmwMT')
    server = FTPServer((HOST, 0), Handler, ioloop=IOLoop())
    # Join the poller before closing its kqueue on macOS.
    stop = threading.Event()
    def poll():
        while not stop.is_set():
            server.serve_forever(timeout=0.1, blocking=False)
    thread = threading.Thread(target=poll, daemon=True)
    thread.start()
    cleanup.callback(server.close_all)
    cleanup.callback(thread.join)
    cleanup.callback(stop.set)
    return f'{folder.name}://alice@{HOST}:{server.socket.getsockname()[1]}'


def dav(root):
    folder = root / 'dav'
    folder.mkdir()
    app = WsgiDAVApp({'provider_mapping': {'/': str(folder)}, 'verbose': 0,
                      'http_authenticator': {'accept_basic': True, 'default_to_digest': False},
                      'simple_dc': {'user_mapping': {'*': {'alice': {'password': 'fixture'}}}}})
    server = Server((HOST, 0), app)
    server.prepare()
    cleanup.callback(server.stop)
    serve(server.serve)
    return f'webdav+http://alice@{HOST}:{server.bind_addr[1]}'


def s3():
    server = ThreadedMotoServer(ip_address=HOST, port=0, verbose=False)
    server.start()
    cleanup.callback(server.stop)
    host, port = server.get_host_and_port()
    client = boto3.client('s3', region_name='us-east-1', endpoint_url=f'http://{host}:{port}',
                          aws_access_key_id='alice', aws_secret_access_key='fixture')
    client.create_bucket(Bucket='studio')
    return f's3+http://alice@{host}:{port}/studio'


with tempfile.TemporaryDirectory() as tmp, contextlib.ExitStack() as cleanup:
    root = Path(tmp).resolve()
    certificates(root)
    addresses = [ftp(root, False), ftp(root, True), dav(root), s3()]
    env = dict(os.environ, SSL_CERT_FILE=str(root / 'root.pem'), NO_PROXY=HOST,
               ELSEWHERE_PROTOCOL_FIXTURES=' '.join(addresses))
    build = subprocess.check_output(['cargo', 'test', '--locked', '--no-run', '--message-format=json'])
    # The protocol round trip is one of the engine crate's tests.
    test = next(x['executable'] for x in map(json.loads, build.splitlines())
                if x.get('executable') and x['target']['name'] == 'engine')
    subprocess.run([test, 'protocol_round_trip', '--ignored', '--nocapture'],
                   env=dict(env, ELSEWHERE_TEST_ROOT_DER=str(root / 'root.der')),
                   check=True, timeout=120)
    if "ELSEWHERE_BIN" in os.environ:
        binary = Path(os.environ["ELSEWHERE_BIN"]).resolve()
    else:
        build = subprocess.check_output(['cargo', 'build', '--locked', '--message-format=json'])
        binary = next(x['executable'] for x in map(json.loads, build.splitlines())
                      if x.get('executable') and x['target']['name'] == 'elsewhere')
    env.update(PATH="", HOME=tmp, CFFIXED_USER_HOME=tmp, XDG_CONFIG_HOME=tmp, DISPLAY="", WAYLAND_DISPLAY="")

    def cli(*args, refusal=None, trusted=True):
        run_env = env.copy()
        if not trusted:
            del run_env["SSL_CERT_FILE"]
        result = subprocess.run([binary, *args, "--json", "--password-stdin"], input="fixture\n",
                                capture_output=True, env=run_env, text=True, timeout=30)
        assert (result.returncode != 0) == (refusal is not None), (args, result.stderr)
        if refusal:
            assert refusal in result.stderr.lower(), result.stderr
        assert "fixture" not in result.stdout + result.stderr
        return [json.loads(row) for row in result.stdout.splitlines()]

    cli("find", addresses[0], "*", refusal="cleartext connection refused")
    cli("find", addresses[1], "*", "--allow-insecure", refusal="certificate", trusted=False)
    file = root / "input.txt"
    file.write_bytes(b"synthetic file")
    for address in addresses:
        if sys.platform == 'darwin' and address.startswith('ftps://'):
            print("macOS FTPS trust tested in Rust only. The CLI uses the unchanged system keychain.")
            continue
        remote = address + "/report%20one.txt"
        receipt = cli("copy", file, remote, "--allow-insecure", "--verify")
        assert receipt[-1]["verified_files"] == 1
        result = cli("find", address, "*.txt", "--allow-insecure")
        assert len(result) == 1 and result[0]["path"] == remote
        output = root / "output.txt"
        cli("copy", remote, output, "--allow-insecure", "--replace", "--verify")
        assert output.read_bytes() == file.read_bytes()
    print("Native CLI round trips and cleartext / untrusted FTPS refusal passed")
    if "--desktop" in sys.argv:
        isolated = {"PATH": os.environ["PATH"], "LIBGL_ALWAYS_SOFTWARE": "1",
                    "SSL_CERT_FILE": env["SSL_CERT_FILE"]}
        for key, name in {"HOME": "home", "XDG_RUNTIME_DIR": "run", "XDG_DATA_HOME": "xdg-data",
                          "XDG_CONFIG_HOME": "config", "XDG_CACHE_HOME": "cache"}.items():
            (root / name).mkdir(mode=0o700)
            isolated[key] = str(root / name)
        subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1440x960x24", "dbus-run-session",
                        "--", "bash", "tests/ftps-keychain.sh", binary, addresses[1], tmp],
                       env=isolated, check=True, timeout=50)
