"""Supply all OpenSSH sockets for one workload in a disposable Linux network namespace.

Only the TCP traffic is in the namespace. Both SSH endpoints still run as
the caller. No addresses, routes or traffic shaping change on the host.
"""
import os
import socket
import select
import subprocess
import sys


def serve(path, ready, mbps, half_rtt, parent_ns):
    if socket.if_nameindex() != [(1, "lo")] or os.readlink("/proc/self/ns/net") == parent_ns:
        raise RuntimeError("expected an isolated network namespace")
    # Apply propagation delay on ingress, after the sender handed off the
    # packets. A queue on the sending socket itself throttles TCP prematurely.
    lossy = os.environ.get("ELSEWHERE_WAN_LOSS") == "1"
    seed = os.environ.get("ELSEWHERE_WAN_SEED")
    commands = [
        ["sysctl", "-q", "-w", "net.ipv4.tcp_wmem=4096 131072 134217728",
         "net.ipv4.tcp_rmem=4096 131072 134217728"],
        ["ip", "link", "set", "lo", "up", "mtu", "1500"],
        ["tc", "qdisc", "add", "dev", "lo", "ingress"],
    ]
    if lossy:
        # A dropped 64 KiB offload aggregate is a burst, not a lost packet.
        # Segment before netem and keep the two loss sequences independent.
        commands.append(["ethtool", "-K", "lo", "tso", "off", "gso", "off", "gro", "off"])
    # Full duplex. A queue shared by both directions makes ACKs wait behind
    # a large data burst and can drastically understate download throughput.
    for i in [1, 2]:
        dev = f"delay{i}"
        loss = ["loss", os.environ["ELSEWHERE_WAN_PERCENT"] + "%"] if lossy else []
        if lossy and seed:
            loss.extend(["seed", str(2 * int(seed) + i)])
        commands.extend([
            ["ip", "link", "add", dev, "type", "ifb"],
            ["ip", "link", "set", dev, "up"],
            ["tc", "filter", "add", "dev", "lo", "parent", "ffff:", "protocol", "ip",
             "u32", "match", "ip", "src", f"127.0.0.{i}/32", "action", "mirred",
             "egress", "redirect", "dev", dev],
            ["tc", "qdisc", "add", "dev", dev, "root", "netem",
             "limit", "100000", "delay", f"{half_rtt}ms", "rate", f"{mbps}mbit", *loss]
        ])
    for command in commands:
        subprocess.run(command, check=True)
    # Keep one namespace alive for the entire workload. Another connection
    # gets its own congestion window but competes for the same two queues.
    with socket.socket(socket.AF_UNIX) as requests, socket.socket() as listener:
        requests.bind(path)
        requests.listen()
        listener.bind(("127.0.0.2", 0))
        listener.listen()
        os.write(ready, b"1")
        os.close(ready)
        count = 0
        while True:
            if sys.stdin in select.select([requests, sys.stdin], [], [])[0]:
                print(f"wan tcp {count}", flush=True)
                return
            with requests.accept()[0] as sender:
                with socket.create_connection(listener.getsockname(), timeout=10,
                                              source_address=("127.0.0.1", 0)) as client:
                    client.settimeout(None)
                    with listener.accept()[0] as server:
                        count += 1
                        try:
                            socket.send_fds(sender, [b"x"], [client.fileno(), server.fileno()])
                        except BrokenPipeError:
                            pass  # The client canceled startup.


def run(path, mbps, rtt, *command):
    read, write = os.pipe()
    with subprocess.Popen(["unshare", "-Urn", sys.executable, __file__,
                           "serve", path, str(write), mbps, rtt, os.readlink("/proc/self/ns/net")],
                          pass_fds=(write,), stdin=subprocess.PIPE) as broker:
        os.close(write)
        with os.fdopen(read, "rb") as ready:
            if not ready.read(1):
                raise RuntimeError("Could not start the network fixture")
        result = subprocess.run(command)
        broker.stdin.close()
        if broker.wait():
            raise RuntimeError("Network fixture failed")
        sys.exit(result.returncode)


def proxy(path, *command):
    with socket.socket(socket.AF_UNIX) as request:
        request.connect(path)
        _, (left, right), _, _ = socket.recv_fds(request, 1, 2)
    with socket.socket(fileno=left) as client, socket.socket(fileno=right) as server:
        subprocess.Popen(command, stdin=server, stdout=server, start_new_session=True)
        with socket.socket(fileno=os.dup(1)) as forward:
            socket.send_fds(forward, [b"x"], [client.fileno()])


if __name__ == "__main__":
    if sys.argv[1] == "serve":
        serve(sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), float(sys.argv[5]) / 2, sys.argv[6])
    elif sys.argv[1] == "run":
        run(*sys.argv[2:])
    else:
        proxy(*sys.argv[2:])
