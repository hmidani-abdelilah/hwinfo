use std::env;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// SMTP configuration read from environment variables:
/// `HWINFO_SMTP_HOST`, `HWINFO_SMTP_PORT`, `HWINFO_SMTP_USER`,
/// `HWINFO_SMTP_PASS`, `HWINFO_EMAIL_FROM`, `HWINFO_EMAIL_TO`.
///
/// Note: this client speaks plaintext SMTP over TCP (no TLS). It is intended
/// for local relays or trusted networks; for public mail servers prefer a
/// relay that accepts plaintext on a local network, or handle TLS upstream.
#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub from: String,
    pub to: String,
}

impl SmtpConfig {
    pub fn from_env() -> Result<Self, String> {
        let host =
            env::var("HWINFO_SMTP_HOST").map_err(|_| "HWINFO_SMTP_HOST is not set".to_string())?;
        let port = env::var("HWINFO_SMTP_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(25);
        let user = env::var("HWINFO_SMTP_USER").unwrap_or_default();
        let password = env::var("HWINFO_SMTP_PASS").unwrap_or_default();
        let from = env::var("HWINFO_EMAIL_FROM")
            .map_err(|_| "HWINFO_EMAIL_FROM is not set".to_string())?;
        let to =
            env::var("HWINFO_EMAIL_TO").map_err(|_| "HWINFO_EMAIL_TO is not set".to_string())?;
        Ok(SmtpConfig {
            host,
            port,
            user,
            password,
            from,
            to,
        })
    }

    pub fn is_configured() -> bool {
        env::var("HWINFO_SMTP_HOST").is_ok()
            && env::var("HWINFO_EMAIL_FROM").is_ok()
            && env::var("HWINFO_EMAIL_TO").is_ok()
    }
}

fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Extracts the bare `<addr>` (or the whole string when no angle brackets).
fn envelope_address(raw: &str) -> &str {
    if let (Some(start), Some(end)) = (raw.find('<'), raw.rfind('>')) {
        &raw[start + 1..end]
    } else {
        raw.trim()
    }
}

struct SmtpSession {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
}

impl SmtpSession {
    fn connect(host: &str, port: u16) -> Result<Self, String> {
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(|e| format!("cannot resolve {host}:{port}: {e}"))?
            .next()
            .ok_or_else(|| format!("no address for {host}:{port}"))?;
        let stream = TcpStream::connect(addr)
            .map_err(|e| format!("cannot connect to {host}:{port}: {e}"))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| format!("set_read_timeout: {e}"))?;
        stream
            .set_write_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| format!("set_write_timeout: {e}"))?;
        let reader = BufReader::new(stream.try_clone().map_err(|e| format!("try_clone: {e}"))?);
        Ok(SmtpSession {
            writer: stream,
            reader,
        })
    }

    fn read_response(&mut self) -> Result<(u32, String), String> {
        let mut text = String::new();
        loop {
            let mut line = String::new();
            let n = self
                .reader
                .read_line(&mut line)
                .map_err(|e| format!("read: {e}"))?;
            if n == 0 {
                return Err("connection closed by server".into());
            }
            let line = line.trim_end_matches(['\r', '\n']);
            if line.len() < 3 {
                continue;
            }
            let code: u32 = line[..3].parse().unwrap_or(0);
            let rest = &line[3..];
            text.push_str(rest.trim_start_matches(['-', ' ']));
            text.push('\n');
            if rest.starts_with(' ') || rest.is_empty() {
                return Ok((code, text));
            }
        }
    }

    fn cmd(&mut self, line: &str) -> Result<(u32, String), String> {
        self.writer
            .write_all(line.as_bytes())
            .map_err(|e| format!("write: {e}"))?;
        self.writer
            .write_all(b"\r\n")
            .map_err(|e| format!("write: {e}"))?;
        self.writer.flush().map_err(|e| format!("flush: {e}"))?;
        self.read_response()
    }

    fn expect(&mut self, line: &str, want: u32) -> Result<String, String> {
        let (code, text) = self.cmd(line)?;
        if code == want {
            Ok(text)
        } else {
            Err(format!("SMTP error after '{line}': {code} {text}")
                .trim()
                .to_string())
        }
    }
}

/// Sends `body` (plain text) as an email report. Plaintext SMTP, optional
/// AUTH LOGIN when `HWINFO_SMTP_USER`/`HWINFO_SMTP_PASS` are set.
pub fn send_report_email(config: &SmtpConfig, subject: &str, body: &str) -> Result<(), String> {
    let from = envelope_address(&config.from);
    let to = envelope_address(&config.to);
    let subject = subject.replace(['\r', '\n'], " ");
    let date = chrono::Local::now().format("%a, %d %b %Y %H:%M:%S %z");
    let message_id = format!(
        "<{}.{}@hwinfo>",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0),
        std::process::id()
    );

    let mut message = String::new();
    message.push_str(&format!("From: {}\r\n", config.from));
    message.push_str(&format!("To: {}\r\n", config.to));
    message.push_str(&format!("Subject: {subject}\r\n"));
    message.push_str(&format!("Date: {date}\r\n"));
    message.push_str(&format!("Message-ID: {message_id}\r\n"));
    message.push_str("MIME-Version: 1.0\r\n");
    message.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    message.push_str("\r\n");
    for line in body.lines() {
        if line.starts_with('.') {
            message.push('.');
        }
        message.push_str(line);
        message.push_str("\r\n");
    }
    message.push_str(".\r\n");

    let mut session = SmtpSession::connect(&config.host, config.port)?;
    let (code, _) = session.read_response()?;
    if code != 220 {
        return Err(format!("SMTP greeting: {code}"));
    }
    let reply = session.expect("EHLO hwinfo", 250)?;
    if !config.user.is_empty() {
        session.expect("AUTH LOGIN", 334)?;
        session.expect(&base64_encode(config.user.as_bytes()), 334)?;
        session.expect(&base64_encode(config.password.as_bytes()), 235)?;
    }
    session.expect(&format!("MAIL FROM:<{from}>"), 250)?;
    session.expect(&format!("RCPT TO:<{to}>"), 250)?;
    session.expect("DATA", 354)?;
    session.expect(&message, 250)?;
    session.expect("QUIT", 221)?;
    crate::log_warn!(
        "email sent via plaintext SMTP to {} (no TLS); {reply}",
        config.host
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn base64_roundtrip() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(
            base64_encode(b"user@example.com"),
            "dXNlckBleGFtcGxlLmNvbQ=="
        );
    }

    #[test]
    fn envelope_address_extracts_bare_addr() {
        assert_eq!(envelope_address("user@example.com"), "user@example.com");
        assert_eq!(
            envelope_address("Jane Doe <jane@example.com>"),
            "jane@example.com"
        );
    }

    #[test]
    fn send_report_email_completes_smtp_conversation() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let saw_mail_from = Arc::new(AtomicBool::new(false));
        let saw_data = Arc::new(AtomicBool::new(false));
        let clone = saw_mail_from.clone();
        let data_flag = saw_data.clone();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut send = |line: &str| {
                stream.write_all(line.as_bytes()).unwrap();
                stream.write_all(b"\r\n").unwrap();
                stream.flush().unwrap();
            };
            send("220 localhost ESMTP mock");
            let mut in_data = false;
            let mut in_auth = 0u8;
            let mut lines = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                let line = line.trim_end();
                if in_data {
                    lines.push_str(line);
                    lines.push('\n');
                    if line == "." {
                        data_flag.store(true, Ordering::SeqCst);
                        send("250 Ok: queued");
                        in_data = false;
                    }
                    continue;
                }
                if line.starts_with("EHLO") {
                    send("250-localhost");
                    send("250 PIPELINING");
                } else if line.starts_with("AUTH") {
                    in_auth = 1;
                    send("334 VXNlcm5hbWU6");
                } else if in_auth == 1 {
                    in_auth = 2;
                    send("334 UGFzc3dvcmQ6");
                } else if in_auth == 2 {
                    in_auth = 0;
                    send("235 Authentication successful");
                } else if line.starts_with("MAIL FROM") {
                    clone.store(true, Ordering::SeqCst);
                    send("250 Ok");
                } else if line.starts_with("RCPT TO") {
                    send("250 Ok");
                } else if line == "DATA" {
                    in_data = true;
                    send("354 End data with <CR><LF>.<CR><LF>");
                } else if line == "QUIT" {
                    send("221 Bye");
                    break;
                }
            }
            lines
        });

        let config = SmtpConfig {
            host: "127.0.0.1".into(),
            port,
            user: "user".into(),
            password: "pass".into(),
            from: "sender@example.com".into(),
            to: "recv@example.com".into(),
        };
        let result = send_report_email(&config, "Test subject", "hello\n.dot line");
        assert!(result.is_ok(), "expected success, got: {result:?}");
        assert!(saw_mail_from.load(Ordering::SeqCst));

        let body = server.join().unwrap();
        assert!(body.contains("Subject: Test subject"), "no subject: {body}");
        assert!(body.contains("..dot line"), "no dot-stuffing: {body}");
        assert!(saw_data.load(Ordering::SeqCst));
    }

    #[test]
    fn unreachable_host_reports_error() {
        let config = SmtpConfig {
            host: "127.0.0.1".into(),
            port: 1,
            user: String::new(),
            password: String::new(),
            from: "a@b.c".into(),
            to: "d@e.f".into(),
        };
        let err = send_report_email(&config, "s", "b").unwrap_err();
        assert!(err.contains("connect"), "unexpected error: {err}");
    }
}
