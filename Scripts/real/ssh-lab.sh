#!/bin/bash
# The SSH lab: a throwaway SSH host with its own Docker engine, for the real remote tests of phase M (docs/real-tests.md, "The SSH lab").
#
#   Scripts/real/ssh-lab.sh [--dry-run] up        build the image, start the container, wait until `docker version` works over ssh
#   Scripts/real/ssh-lab.sh [--dry-run] status    say whether it runs and whether the three ssh aliases behave
#   Scripts/real/ssh-lab.sh [--dry-run] env       print `export` lines for the tests (the ssh program, the config, the aliases)
#   Scripts/real/ssh-lab.sh [--dry-run] down      remove the container, the image and the state directory
#
# What it makes: one container (image of docker:dind plus openssh-server, privileged so that its dockerd can run) with sshd on
# 127.0.0.1:$SSH_LAB_PORT and a dockerd of its own inside. The Docker of the machine only runs that container; nothing in the lab touches its
# images, containers or volumes, and the container's engine is a separate one. The login is `lab`, with a key generated here (no password).
# Everything the client needs lives in the state directory ($SSH_LAB_DIR, default /tmp/dk-sshlab-<uid>): the keys, a known_hosts, an ssh_config
# and a wrapper `bin/ssh` that adds `-F <ssh_config>`. Never the owner's ~/.ssh, ~/.docker, ~/.kube or ~/.colima.
#
# Three aliases in that ssh_config match the three cases of tools/fake-ssh:
#   desk-lab               the host key is in known_hosts and the key is accepted      -> works
#   desk-lab-unknown-key   known_hosts is empty                                        -> "Host key verification failed."
#   desk-lab-auth-fails    a key the host does not know                                -> "Permission denied (publickey)."
#
# Variables: SSH_LAB_DIR (state; must be under /tmp, /var/tmp or $TMPDIR and not inside any .ssh), SSH_LAB_PORT (default 2299),
# SSH_LAB_NAME (container name, default dk-sshlab), SSH_LAB_FORCE=1 (allow macOS, where the Docker is usually the owner's; the lab is meant
# for the Linux test host qnix1).
set -euo pipefail

dry=0
if [[ "${1:-}" == "--dry-run" ]]; then dry=1; shift; fi
cmd="${1:-}"

port="${SSH_LAB_PORT:-2299}"
name="${SSH_LAB_NAME:-dk-sshlab}"
image="${name}:1"
dir="${SSH_LAB_DIR:-/tmp/dk-sshlab-$(id -u)}"
user=lab

usage() { sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//' >&2; }
die() { echo "ssh-lab: $*" >&2; exit 2; }

[[ "$cmd" =~ ^(up|down|status|env)$ ]] || { usage; die "usage: ssh-lab.sh [--dry-run] up|down|status|env"; }
[[ "$port" =~ ^[0-9]+$ && "$port" -ge 1024 && "$port" -le 65535 ]] || die "SSH_LAB_PORT must be a number from 1024 to 65535"
[[ "$name" =~ ^[a-zA-Z0-9][a-zA-Z0-9_.-]*$ ]] || die "SSH_LAB_NAME is not a plain container name"
case "$dir" in
  *.ssh*|*..*) die "SSH_LAB_DIR ($dir) must not be inside a .ssh folder or use .." ;;
  /tmp/?*|/var/tmp/?*) ;;
  *) if [[ -n "${TMPDIR:-}" && "$dir" == "${TMPDIR%/}"/?* ]]; then :; else die "SSH_LAB_DIR ($dir) must be under /tmp, /var/tmp or \$TMPDIR"; fi ;;
esac
if [[ "$(uname -s)" == "Darwin" && "${SSH_LAB_FORCE:-}" != "1" ]]; then
  die "this is a Mac: its Docker is probably the owner's. The lab is for the Linux test host (qnix1). Set SSH_LAB_FORCE=1 to run it here anyway."
fi

# say <text>: what a step does. run <command...>: do it, or only print it with --dry-run.
say() { echo "$*"; }
run() {
  if ((dry)); then printf '+'; printf ' %q' "$@"; echo; else "$@"; fi
}
need() { ((dry)) || command -v "$1" > /dev/null || die "$1 is not installed (the lab needs docker, ssh and ssh-keygen)"; }

ssh_real() { command -v ssh || echo ssh; }
alias_ssh() {   # alias_ssh <alias> <remote command...>: runs through the wrapper, never reads ~/.ssh
  local a="$1"; shift
  "$dir/bin/ssh" -o BatchMode=yes -o ConnectTimeout=5 "$a" "$@"
}

write_image() {
  mkdir -p "$dir/image"
  cat > "$dir/image/Dockerfile" <<'DOCKERFILE'
FROM docker:27-dind
RUN apk add --no-cache openssh-server bash \
 && adduser -D -s /bin/bash lab \
 && echo "lab:$(head -c 24 /dev/urandom | base64)" | chpasswd \
 && printf '%s\n' 'PasswordAuthentication no' 'PubkeyAuthentication yes' 'AllowUsers lab' 'PermitRootLogin no' >> /etc/ssh/sshd_config
COPY entrypoint.sh /usr/local/bin/lab-entrypoint
ENV DOCKER_TLS_CERTDIR=""
EXPOSE 22
ENTRYPOINT ["/usr/local/bin/lab-entrypoint"]
DOCKERFILE
  cat > "$dir/image/entrypoint.sh" <<'ENTRYPOINT'
#!/bin/sh
set -eu
mkdir -p /home/lab/.ssh
printf '%s\n' "$LAB_PUBKEY" > /home/lab/.ssh/authorized_keys
chown -R lab:lab /home/lab/.ssh && chmod 700 /home/lab/.ssh && chmod 600 /home/lab/.ssh/authorized_keys
ssh-keygen -A > /dev/null
# The private engine: its socket belongs to group lab, so `lab` can run `docker system dial-stdio` like any remote host.
dockerd-entrypoint.sh dockerd --host=unix:///var/run/docker.sock --group=lab > /var/log/dockerd.log 2>&1 &
exec /usr/sbin/sshd -D -e
ENTRYPOINT
}

write_client_files() {
  local hostkey
  mkdir -p "$dir/bin"
  : > "$dir/known_hosts_empty"
  hostkey="$(docker exec "$name" cat /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f1,2)"
  printf '[127.0.0.1]:%s %s\n' "$port" "$hostkey" > "$dir/known_hosts"
  cat > "$dir/ssh_config" <<CONFIG
Host desk-lab desk-lab-unknown-key desk-lab-auth-fails
  HostName 127.0.0.1
  Port $port
  User $user
  IdentitiesOnly yes
  StrictHostKeyChecking yes
  GlobalKnownHostsFile /dev/null
  PasswordAuthentication no

Host desk-lab
  IdentityFile $dir/id_ed25519
  UserKnownHostsFile $dir/known_hosts

Host desk-lab-unknown-key
  IdentityFile $dir/id_ed25519
  UserKnownHostsFile $dir/known_hosts_empty

Host desk-lab-auth-fails
  IdentityFile $dir/id_unauthorized
  UserKnownHostsFile $dir/known_hosts
CONFIG
  printf '#!/bin/sh\nexec %s -F %s "$@"\n' "$(ssh_real)" "$dir/ssh_config" > "$dir/bin/ssh"
  chmod 755 "$dir/bin/ssh"
}

do_up() {
  need docker; need ssh; need ssh-keygen
  say "state directory: $dir (marker .ssh-lab; keys, known_hosts, ssh_config, bin/ssh; mode 0700)"
  if ((dry)); then
    say "+ write $dir/image/{Dockerfile,entrypoint.sh} (docker:27-dind + openssh-server, user $user, key-only login)"
    say "+ ssh-keygen: $dir/id_ed25519 (accepted) and $dir/id_unauthorized (not accepted)"
  else
    [[ ! -e "$dir" ]] || [[ -f "$dir/.ssh-lab" ]] || die "$dir exists and is not an ssh-lab folder: choose another SSH_LAB_DIR"
    mkdir -p "$dir"; chmod 700 "$dir"; : > "$dir/.ssh-lab"
    if docker ps -a --format '{{.Names}}' | grep -qx "$name"; then die "container $name already exists: run '$0 down' first"; fi
    write_image
  fi
  run docker build -t "$image" "$dir/image"
  # The container needs the public key before it starts, so the keys are made first, the client files after its host key exists.
  if ((dry)); then
    run docker run -d --name "$name" --privileged -p "127.0.0.1:$port:22" -e "LAB_PUBKEY=<contents of $dir/id_ed25519.pub>" "$image"
    say "+ wait until: ssh -F $dir/ssh_config desk-lab docker version   (up to 120 s)"
    say "+ write $dir/known_hosts from the container's host key (not ssh-keyscan, not the owner's known_hosts), $dir/ssh_config, $dir/bin/ssh"
    say "+ ssh-lab is up: run '$0 env' for the variables of the tests"
    return 0
  fi
  umask 077
  ssh-keygen -q -t ed25519 -N '' -C ssh-lab -f "$dir/id_ed25519"
  ssh-keygen -q -t ed25519 -N '' -C ssh-lab-unauthorized -f "$dir/id_unauthorized"
  local pub
  pub="$(cat "$dir/id_ed25519.pub")"
  docker run -d --name "$name" --privileged -p "127.0.0.1:$port:22" -e "LAB_PUBKEY=$pub" "$image" > /dev/null
  local i
  for ((i = 0; i < 60; i++)); do
    docker exec "$name" test -s /etc/ssh/ssh_host_ed25519_key.pub 2> /dev/null && break
    sleep 1
  done
  write_client_files
  for ((i = 0; i < 60; i++)); do
    if alias_ssh desk-lab docker version --format '{{.Server.Version}}' > "$dir/version" 2> /dev/null; then
      say "ssh-lab is up: Docker $(cat "$dir/version") answers over ssh on 127.0.0.1:$port"
      say "run '$0 env' for the variables of the tests"
      return 0
    fi
    sleep 2
  done
  docker logs --tail 20 "$name" >&2 || true
  die "the lab did not answer in 120 s (see the log above); '$0 down' cleans up"
}

do_down() {
  need docker
  run docker rm -f "$name" || true
  run docker rmi -f "$image" || true
  if ((dry)); then
    say "+ remove $dir (only when it holds the marker file .ssh-lab)"
  elif [[ -f "$dir/.ssh-lab" ]]; then
    rm -rf "$dir"
    say "ssh-lab is down: container, image and $dir are gone"
  else
    say "no $dir to remove"
  fi
}

do_env() {
  cat <<ENV
export DESK_SSH_LAB_DIR='$dir'
export DESK_SSH_LAB_PROGRAM='$dir/bin/ssh'
export DESK_SSH_LAB_CONFIG='$dir/ssh_config'
export DESK_SSH_LAB_HOST='desk-lab'
export DESK_SSH_LAB_HOST_UNKNOWN_KEY='desk-lab-unknown-key'
export DESK_SSH_LAB_HOST_AUTH_FAILS='desk-lab-auth-fails'
ENV
}

do_status() {
  need docker
  if ((dry)); then
    run docker ps --filter "name=^${name}\$"
    say "+ for each alias (desk-lab, desk-lab-unknown-key, desk-lab-auth-fails): ssh -F $dir/ssh_config <alias> docker version"
    return 0
  fi
  if ! docker ps --format '{{.Names}}' | grep -qx "$name"; then say "ssh-lab is not running"; return 1; fi
  [[ -x "$dir/bin/ssh" ]] || die "the container runs but $dir/bin/ssh is missing: '$0 down' and 'up' again"
  local alias_ err rc=0
  for alias_ in desk-lab desk-lab-unknown-key desk-lab-auth-fails; do
    if err="$(alias_ssh "$alias_" docker version --format '{{.Server.Version}}' 2>&1)"; then
      say "$alias_: works (Docker $err)"
    else
      say "$alias_: fails as designed: $(echo "$err" | tail -n 1)"
      [[ "$alias_" != desk-lab ]] || rc=1
    fi
  done
  return "$rc"
}

case "$cmd" in
  up) do_up ;;
  down) do_down ;;
  env) do_env ;;
  status) do_status ;;
esac
