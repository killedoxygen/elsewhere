# Shared local test fixture. The SSH client and server talk only over pipes.
# The caller owns the temporary root and its cleanup.
fixture_keys=${1:?Missing test key directory}
sshd=$(command -v sshd)
ssh=$(command -v ssh)
export HOME="$root/home" XDG_CONFIG_HOME="$root/config" LIBGL_ALWAYS_SOFTWARE=1
unset WAYLAND_DISPLAY SSH_AUTH_SOCK SSH_ASKPASS
mkdir -p "$HOME/.ssh" "$root/remote" "$root/bin"
ssh-keygen -q -t ed25519 -N '' -f "$fixture_keys/host"
ssh-keygen -q -t ed25519 -N '' -f "$fixture_keys/client"
echo "fixture.invalid $(cat "$fixture_keys/host.pub")" > "$root/known_hosts"
cat > "$root/sshd_config" <<CONFIG
HostKey "$fixture_keys/host"
AuthorizedKeysFile "$fixture_keys/client.pub"
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
AllowUsers $(id -un)
Subsystem sftp internal-sftp -d "$root/remote"
CONFIG
cat > "$HOME/.ssh/config" <<CONFIG
Host fixture
  HostName fixture.invalid
  ProxyCommand "$sshd" -i -f "$root/sshd_config" -E "$root/server.log"
  IdentityFile "$fixture_keys/client"
  IdentitiesOnly yes
  BatchMode yes
  StrictHostKeyChecking yes
  UserKnownHostsFile "$root/known_hosts"
CONFIG
# OpenSSH gets the home directory from the OS user database, not HOME.
cat > "$root/bin/ssh" <<WRAPPER
#!/bin/sh
case "\$*" in
    *"-G -s -- demo@100.64.99.1 sftp")
        # A local configuration query is not a connection attempt.
        exec "$ssh" -F /dev/null "\$@" ;;
    *"demo@100.64.99.1 sftp")
        echo attempt >> "$root/peer-request"
        echo "Fixture offline" >&2
        exit 1 ;;
    *"fixture sftp") exec "$ssh" -F "$HOME/.ssh/config" "\$@" ;;
    *) exit 1 ;;
esac
WRAPPER
chmod +x "$root/bin/ssh"
