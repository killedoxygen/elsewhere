//! What went wrong, in words. The line a tool printed is kept for whoever asks.

/// A short explanation for recognized transport and sign-in failures.
pub fn connecting(raw: &str) -> &'static str {
    let said = raw.to_lowercase();
    let has = |needle: &str| said.contains(needle);
    if has("unsupported protocol") {
        "Use SFTP, FTP, FTPS, WebDAV or S3."
    } else if has("system openssh is unavailable") {
        "Use a direct address or install OpenSSH for this alias."
    } else if has("revoked") {
        "The server key was revoked. Contact the administrator."
    } else if has("certificate authority") || has("server certificates") {
        "Select Always use OpenSSH in Settings for certificates."
    } else if has("could not unlock") {
        "Check the passphrase for the selected key."
    } else if has("connection refused") {
        "It refused the connection."
    } else if has("timed out") {
        "It didn’t answer in time."
    } else if has("could not resolve") || has("name or service not known") {
        "That name doesn’t lead to an address."
    } else if has("host key verification failed") {
        "Its host key isn’t the one this computer remembers."
    } else if has("too many authentication failures") {
        "It stopped listening after too many sign-in attempts."
    } else if has("permission denied") {
        "It turned down the sign-in."
    } else if has("no route to host") || has("network is unreachable") {
        "There is no way to it from this network."
    } else if has("connection reset") || has("connection closed") {
        "It closed the connection."
    } else if has("sftp handshake failed") {
        "The SFTP session ended during setup."
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_failures_are_said_plainly_and_the_rest_are_left_alone() {
        assert_eq!(
            connecting("ssh: connect to host lab port 22: Connection refused"),
            "It refused the connection."
        );
        assert_eq!(
            connecting("alex@lab: Permission denied (publickey)."),
            "It turned down the sign-in."
        );
        assert_eq!(connecting("kex_exchange_identification: banner"), "");
    }
}
