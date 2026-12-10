# ssh stderr golden files

What `ssh` and the remote shell write on standard error, one file per failure, with the exit code on the last line (`exit N`).

* Recorded with OpenSSH on macOS against a throwaway `sshd` of the same version on 127.0.0.1:2299 (own host key, own authorized key, `-F /dev/null`,
  a temporary `UserKnownHostsFile`; nothing of `~/.ssh` is read): `unknown-hostkey`, `auth-failed`, `refused`, `resolve`, `timeout`, `docker-missing-zsh`.
* Written by hand from the OpenSSH and Docker sources, because the lab could not produce them: `changed-key`, `docker-missing-bash`,
  `docker-missing-sh`, `docker-permission-denied`, `docker-daemon-down`, `closed-by-host`.
