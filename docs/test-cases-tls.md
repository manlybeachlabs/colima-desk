# Test cases: Docker over TCP and TLS (desk_core::docker::transport::tls)

Issue ENG-010 (`docs/backlog/v0.3/11-engine/README.md` in the ops repo). There is no TLS section in the specs yet (`docs/spec-targets.md` does not exist
in this repo): the words and codes below are the ones this module decided, listed in the module's doc comment. Swift counterpart: none (new).

Tests are in `crates/desk_core/src/docker/transport/tls.rs` (module `tests`): a self-signed CA made by `rcgen` inside the test, and a TLS
server on `127.0.0.1` (never the owner's Docker). CASE-TLS-14 puts a TLS front on the Swift package's `fake-dockerd` and is skipped with a
message when the binary is not built (`swift build --product fake-dockerd`, or set `FAKE_DOCKERD`; `DESK_REQUIRE_FAKE_DOCKERD=1` makes that a failure).

How each failure reads (code · plain message · hint):

| Failure | code |
|---|---|
| nobody listens, host not found | `docker-unreachable` "Cannot reach Docker at tcp://host:2376: connection refused" |
| no answer in time (connect or handshake) | `timeout` "Docker did not answer within N seconds" |
| the server's certificate is not trusted (wrong CA, expired, wrong name) | `host-key-unknown` (the server could not be proven to be the right one; never skipped unless the user turns verification off) |
| the server refuses our client certificate, or wants one and we gave none | `auth-failed` |
| a CA, certificate or key file that cannot be read | `invalid-input` |

| id | Given · When · Then | prio | test |
|---|---|---|---|
| CASE-TLS-01 | A TLS server that wants a client certificate, signed by the test CA · list containers through `DockerContainers` over `TlsTransport` · the golden list arrives | P0 | `case_tls_01_list_containers_over_mutual_tls` |
| CASE-TLS-02 | A server with a certificate of an unknown CA and verification off · connect · works | P0 | `case_tls_02_verify_off_accepts_an_unknown_server` |
| CASE-TLS-03 | A server signed by another CA · connect with verification on · `host-key-unknown`, plain words, names the endpoint | P0 | `case_tls_03_wrong_ca_is_host_key_unknown` |
| CASE-TLS-04 | A certificate for another name · connect to `127.0.0.1` · `host-key-unknown` | P0 | `case_tls_04_wrong_name_is_host_key_unknown` |
| CASE-TLS-05 | A server that requires a client certificate, none given · first exchange · `auth-failed` | P0 | `case_tls_05_missing_client_certificate_is_auth_failed` |
| CASE-TLS-06 | A client certificate from another CA · first exchange · `auth-failed` | P0 | `case_tls_06_untrusted_client_certificate_is_auth_failed` |
| CASE-TLS-07 | A port nobody listens on · connect (TLS and plain) · `docker-unreachable` with "connection refused" and the endpoint | P0 | `case_tls_07_refused_is_docker_unreachable` |
| CASE-TLS-08 | A server that accepts and never answers the handshake · connect with a short limit · `timeout` | P0 | `case_tls_08_silent_server_times_out` |
| CASE-TLS-09 | Garbage as the CA, the certificate or the key, or a missing file · build the configuration · `invalid-input` naming what is wrong | P0 | `case_tls_09_bad_files_are_invalid_input` |
| CASE-TLS-10 | A plain `tcp://` server · connect, send, receive · bytes both ways, end is `None` | P0 | `case_tls_10_plain_tcp_round_trip` |
| CASE-TLS-11 | A pending receive over TLS · close · the receive ends with `None` | P0 | `case_tls_11_close_ends_a_pending_receive` |
| CASE-TLS-12 | A TLS echo · send and receive at the same time from two tasks · every byte comes back, large payload included | P0 | `case_tls_12_send_and_receive_at_the_same_time` |
| CASE-TLS-13 | Endpoints `tcp://h`, `tcp://h:2376`, `tcp://[::1]:2376`, `http://h`, `tcp://` · parse · host and port (default 2375) or `invalid-input` | P0 | `case_tls_13_endpoints_parse` |
| CASE-TLS-14 | `fake-dockerd` busy-20 behind a TLS front with a client certificate · list · 20 containers | P0 | `case_tls_14_fake_dockerd_over_tls` |
| CASE-TLS-15 | A folder with `ca.pem`, `cert.pem`, `key.pem` (Docker's `DOCKER_CERT_PATH`) · load · works against the mutual-TLS server | P0 | `case_tls_15_loads_the_docker_cert_folder` |
