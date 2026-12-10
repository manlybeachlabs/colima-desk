// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Reads the facts the Docker permission page needs: a connect to the socket, `/etc/group`, `/etc/passwd`, the process's groups and the
//! rootless socket. Only reads; nothing is changed. Every source is a parameter so a test can point them at a temporary folder.

use desk_state::permissions::{safe_user, Connect, Facts, FactsSource};
use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// Where the facts come from.
#[derive(Clone, Debug)]
pub struct Sources {
    pub socket: PathBuf,
    pub etc_group: PathBuf,
    pub etc_passwd: PathBuf,
    pub proc_status: PathBuf,
    pub runtime_dir: Option<PathBuf>,
}

impl Sources {
    /// The real system.
    pub fn system() -> Self {
        Self {
            socket: PathBuf::from("/var/run/docker.sock"),
            etc_group: PathBuf::from("/etc/group"),
            etc_passwd: PathBuf::from("/etc/passwd"),
            proc_status: PathBuf::from("/proc/self/status"),
            runtime_dir: std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
        }
    }
}

fn connect(socket: &Path) -> Connect {
    match UnixStream::connect(socket) {
        Ok(_) => Connect::Ok,
        Err(e) => match e.kind() {
            ErrorKind::PermissionDenied => Connect::Denied,
            ErrorKind::NotFound => Connect::Missing,
            ErrorKind::ConnectionRefused => Connect::Refused,
            _ => Connect::Other(e.to_string()),
        },
    }
}

/// `(uid, groups)` from a `/proc/<pid>/status` text.
fn ids(status: &str) -> (Option<u32>, Vec<u32>) {
    let field = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .map(|rest| {
                rest.split_whitespace()
                    .filter_map(|n| n.parse::<u32>().ok())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    (field("Uid:").first().copied(), field("Groups:"))
}

/// The real reader: blocking file and socket reads, so the page calls it from an effect, never from the UI thread.
impl FactsSource for Sources {
    fn read(&self) -> Facts {
        read_facts(self)
    }
}

pub fn read_facts(src: &Sources) -> Facts {
    let status = std::fs::read_to_string(&src.proc_status).unwrap_or_default();
    let (uid, groups) = ids(&status);
    let user = uid
        .and_then(|uid| {
            let passwd = std::fs::read_to_string(&src.etc_passwd).ok()?;
            passwd.lines().find_map(|l| {
                let f: Vec<&str> = l.split(':').collect();
                (f.len() > 2 && f[2].parse::<u32>().ok() == Some(uid)).then(|| f[0].to_string())
            })
        })
        .or_else(|| std::env::var("USER").ok())
        .and_then(|n| safe_user(&n));

    // docker:x:999:alice,bob
    let group_text = std::fs::read_to_string(&src.etc_group).unwrap_or_default();
    let docker = group_text.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.first() == Some(&"docker")).then(|| {
            (
                f.get(2).and_then(|g| g.parse::<u32>().ok()),
                f.get(3).copied().unwrap_or(""),
            )
        })
    });
    let listed_in_group = match (&docker, &user) {
        (Some((_, members)), Some(u)) => members.split(',').any(|m| m == u),
        _ => false,
    };
    let session_has_group = docker
        .as_ref()
        .and_then(|(gid, _)| *gid)
        .is_some_and(|gid| groups.contains(&gid));
    let rootless_socket = src
        .runtime_dir
        .as_ref()
        .map(|d| d.join("docker.sock"))
        .filter(|p| p.exists())
        .map(|p| p.display().to_string());
    Facts {
        user,
        connect: connect(&src.socket),
        group_exists: docker.is_some(),
        listed_in_group,
        session_has_group,
        rootless_socket,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    struct Dir(PathBuf);
    impl Dir {
        fn new(n: &str) -> Self {
            let p =
                std::env::temp_dir().join(format!("colima-desk-probe-{n}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn sources(&self, groups: &str) -> Sources {
            std::fs::write(self.0.join("group"), "root:x:0:\ndocker:x:999:alice,bob\n").unwrap();
            std::fs::write(
                self.0.join("passwd"),
                "root:x:0:0::/root:/bin/sh\nalice:x:1000:1000::/home/alice:/bin/sh\n",
            )
            .unwrap();
            std::fs::write(
                self.0.join("status"),
                format!("Name:\tx\nUid:\t1000\t1000\t1000\t1000\nGroups:\t{groups}\n"),
            )
            .unwrap();
            Sources {
                socket: self.0.join("docker.sock"),
                etc_group: self.0.join("group"),
                etc_passwd: self.0.join("passwd"),
                proc_status: self.0.join("status"),
                runtime_dir: Some(self.0.clone()),
            }
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn linux_s16_the_facts_name_the_user_the_group_and_a_missing_socket() {
        let d = Dir::new("missing");
        let f = read_facts(&d.sources("4 24 1000"));
        assert_eq!(f.user.as_deref(), Some("alice"));
        assert_eq!(f.connect, Connect::Missing);
        assert!(f.group_exists && f.listed_in_group && !f.session_has_group);
        assert_eq!(f.rootless_socket, None);
    }

    #[test]
    fn linux_s18_a_session_with_the_group_and_a_live_socket_is_reachable() {
        let d = Dir::new("live");
        let src = d.sources("4 999");
        let _listener = UnixListener::bind(&src.socket).unwrap();
        let f = read_facts(&src);
        assert_eq!(f.connect, Connect::Ok);
        assert!(f.session_has_group);
        assert_eq!(
            f.rootless_socket.as_deref(),
            Some(src.socket.to_str().unwrap())
        );
    }

    #[test]
    fn linux_s19_a_socket_file_nobody_listens_on_is_refused() {
        let d = Dir::new("stale");
        let src = d.sources("4");
        drop(UnixListener::bind(&src.socket).unwrap()); // the file stays, nobody answers
        assert_eq!(read_facts(&src).connect, Connect::Refused);
    }
}
