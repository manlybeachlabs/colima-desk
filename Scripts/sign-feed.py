#!/usr/bin/env python3
"""Sign and check the update feeds (updates-S12): Ed25519 over the bytes of the feed file, written as base64 of the 64 raw bytes to
`<feed>.sig`. The same format as `desk_update::feed::sign_feed`, so the app verifies what this writes (crates/desk_update/tests/sign_feed_script.rs
runs both ways). Works for `releases.<channel>.json` (vpk pack) and `linux-packages.<channel>.json` (Scripts/package-linux.sh).

  Scripts/sign-feed.py --seed-file SEEDFILE FEED.json [FEED.json ...]     write FEED.json.sig for each
  Scripts/sign-feed.py --check --public BASE64 FEED.json [FEED.json ...]  verify each FEED.json.sig; exit 1 if any fails
  Scripts/sign-feed.py --seed-file SEEDFILE --print-public                print the public key (base64) of the seed

SEEDFILE holds the private key as base64 on one line (blank lines and lines starting with # are ignored): 32 bytes, the seed, which is
what Sparkle's `generate_keys -x` exports. A file that holds 64 bytes (seed then public key, the libsodium form) is accepted: the first
32 bytes are the seed, and the last 32 must be that seed's public key or the script stops. The seed is never printed, not in an error
either.

Engine: the `cryptography` package when it is installed, else a pure-python Ed25519 (the RFC 8032 section 6 reference, no dependency)
that is used for this signing only (it is not constant time: fine for a signature made on the release machine, not for a server).
`--engine pure|cryptography|auto` chooses (default auto); the tests run both.
"""
import argparse
import base64
import hashlib
import pathlib
import sys

# ---------------------------------------------------------------------------------------------------------------------------------
# The pure-python Ed25519 (RFC 8032, section 6; the reference code, with the checks of the verifier added)
# ---------------------------------------------------------------------------------------------------------------------------------
_P = 2**255 - 19
_L = 2**252 + 27742317777372353535851937790883648493
_D = -121665 * pow(121666, _P - 2, _P) % _P
_I = pow(2, (_P - 1) // 4, _P)


def _inv(x):
    return pow(x, _P - 2, _P)


def _recover_x(y, sign):
    if y >= _P:
        return None
    x2 = (y * y - 1) * _inv(_D * y * y + 1) % _P
    if x2 == 0:
        return None if sign else 0
    x = pow(x2, (_P + 3) // 8, _P)
    if (x * x - x2) % _P != 0:
        x = x * _I % _P
    if (x * x - x2) % _P != 0:
        return None
    if (x & 1) != sign:
        x = _P - x
    return x


_GY = 4 * _inv(5) % _P
_GX = _recover_x(_GY, 0)
_G = (_GX, _GY, 1, _GX * _GY % _P)
_ZERO = (0, 1, 1, 0)


def _add(p, q):
    a = (p[1] - p[0]) * (q[1] - q[0]) % _P
    b = (p[1] + p[0]) * (q[1] + q[0]) % _P
    c = 2 * p[3] * q[3] * _D % _P
    d = 2 * p[2] * q[2] % _P
    e, f, g, h = b - a, d - c, d + c, b + a
    return (e * f % _P, g * h % _P, f * g % _P, e * h % _P)


def _mul(s, p):
    q = _ZERO
    while s > 0:
        if s & 1:
            q = _add(q, p)
        p = _add(p, p)
        s >>= 1
    return q


def _equal(p, q):
    return (p[0] * q[2] - q[0] * p[2]) % _P == 0 and (p[1] * q[2] - q[1] * p[2]) % _P == 0


def _compress(p):
    zi = _inv(p[2])
    x, y = p[0] * zi % _P, p[1] * zi % _P
    return int.to_bytes(y | ((x & 1) << 255), 32, "little")


def _decompress(s):
    if len(s) != 32:
        return None
    y = int.from_bytes(s, "little")
    sign = y >> 255
    y &= (1 << 255) - 1
    x = _recover_x(y, sign)
    return None if x is None else (x, y, 1, x * y % _P)


def _sha512_int(data):
    return int.from_bytes(hashlib.sha512(data).digest(), "little")


def _expand(seed):
    h = hashlib.sha512(seed).digest()
    a = int.from_bytes(h[:32], "little")
    a &= (1 << 254) - 8
    a |= 1 << 254
    return a, h[32:]


def _pure_public(seed):
    return _compress(_mul(_expand(seed)[0], _G))


def _pure_sign(seed, message):
    a, prefix = _expand(seed)
    public = _compress(_mul(a, _G))
    r = _sha512_int(prefix + message) % _L
    big_r = _compress(_mul(r, _G))
    k = _sha512_int(big_r + public + message) % _L
    s = (r + k * a) % _L
    return big_r + int.to_bytes(s, 32, "little")


def _pure_verify(public, message, signature):
    if len(public) != 32 or len(signature) != 64:
        return False
    a = _decompress(public)
    r = _decompress(signature[:32])
    if a is None or r is None:
        return False
    s = int.from_bytes(signature[32:], "little")
    if s >= _L:
        return False
    k = _sha512_int(signature[:32] + public + message) % _L
    return _equal(_mul(s, _G), _add(r, _mul(k, a)))


# ---------------------------------------------------------------------------------------------------------------------------------
# One interface over the two engines
# ---------------------------------------------------------------------------------------------------------------------------------
class Engine:
    def __init__(self, wanted):
        self.name = "pure-python (RFC 8032 reference)"
        self._crypto = None
        if wanted in ("auto", "cryptography"):
            try:
                from cryptography.hazmat.primitives.asymmetric import ed25519
                from cryptography.hazmat.primitives import serialization
                from cryptography.exceptions import InvalidSignature

                self._crypto = (ed25519, serialization, InvalidSignature)
                self.name = "cryptography"
            except ImportError:
                if wanted == "cryptography":
                    sys.exit("sign-feed: the cryptography package is not installed")

    def public(self, seed):
        if self._crypto:
            ed25519, serialization, _ = self._crypto
            key = ed25519.Ed25519PrivateKey.from_private_bytes(seed)
            return key.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
        return _pure_public(seed)

    def sign(self, seed, message):
        if self._crypto:
            ed25519, _, _ = self._crypto
            return ed25519.Ed25519PrivateKey.from_private_bytes(seed).sign(message)
        return _pure_sign(seed, message)

    def verify(self, public, message, signature):
        if self._crypto:
            ed25519, _, invalid = self._crypto
            try:
                ed25519.Ed25519PublicKey.from_public_bytes(public).verify(signature, message)
                return True
            except (invalid, ValueError):
                return False
        return _pure_verify(public, message, signature)


def read_seed(engine, path):
    """The 32-byte seed of a key file (see the module text). Stops with a message that never contains the key."""
    try:
        text = pathlib.Path(path).read_text()
    except OSError as e:
        sys.exit(f"sign-feed: cannot read the seed file {path}: {e.strerror}")
    lines = [l.strip() for l in text.splitlines() if l.strip() and not l.strip().startswith("#")]
    if len(lines) != 1:
        sys.exit("sign-feed: the seed file must hold one base64 line")
    try:
        raw = base64.b64decode(lines[0], validate=True)
    except ValueError:
        sys.exit("sign-feed: the seed file is not base64")
    if len(raw) == 32:
        return raw
    if len(raw) == 64:
        seed, public = raw[:32], raw[32:]
        if engine.public(seed) != public:
            sys.exit("sign-feed: the seed file holds 64 bytes but the last 32 are not the public key of the first 32")
        return seed
    sys.exit(f"sign-feed: the seed file holds {len(raw)} bytes; it must hold 32 (the seed) or 64 (seed and public key)")


def read_public(text):
    try:
        raw = base64.b64decode(text.strip(), validate=True)
    except ValueError:
        sys.exit("sign-feed: --public is not base64")
    if len(raw) != 32:
        sys.exit("sign-feed: --public must be 32 bytes as base64")
    return raw


def main(argv):
    ap = argparse.ArgumentParser(description="Sign and check update feeds (Ed25519, the format of desk_update::feed::sign_feed).")
    ap.add_argument("--seed-file", help="the private key file (base64 of the 32-byte seed)")
    ap.add_argument("--check", action="store_true", help="verify FEED.sig instead of writing it")
    ap.add_argument("--public", help="with --check: the public key, base64")
    ap.add_argument("--print-public", action="store_true", help="print the public key of --seed-file")
    ap.add_argument("--engine", choices=["auto", "pure", "cryptography"], default="auto")
    ap.add_argument("--quiet", action="store_true")
    ap.add_argument("feeds", nargs="*", help="the feed files (releases.stable.json, linux-packages.stable.json)")
    args = ap.parse_args(argv)
    engine = Engine("pure" if args.engine == "pure" else args.engine)

    if args.print_public:
        if not args.seed_file:
            ap.error("--print-public needs --seed-file")
        print(base64.b64encode(engine.public(read_seed(engine, args.seed_file))).decode())
        return 0
    if not args.feeds:
        ap.error("name at least one feed file")
    if args.check:
        if not args.public:
            ap.error("--check needs --public")
        public = read_public(args.public)
        bad = 0
        for feed in args.feeds:
            sig_path = pathlib.Path(feed + ".sig")
            try:
                message = pathlib.Path(feed).read_bytes()
                signature = base64.b64decode(sig_path.read_text().strip(), validate=True)
            except (OSError, ValueError) as e:
                print(f"FAIL {feed}: no readable feed or signature ({getattr(e, 'strerror', None) or 'not base64'})")
                bad += 1
                continue
            if engine.verify(public, message, signature):
                if not args.quiet:
                    print(f"OK   {feed}")
            else:
                print(f"FAIL {feed}: the signature does not match")
                bad += 1
        return 1 if bad else 0
    if not args.seed_file:
        ap.error("signing needs --seed-file")
    seed = read_seed(engine, args.seed_file)
    public = engine.public(seed)
    for feed in args.feeds:
        try:
            message = pathlib.Path(feed).read_bytes()
        except OSError as e:
            sys.exit(f"sign-feed: cannot read {feed}: {e.strerror}")
        signature = engine.sign(seed, message)
        if not engine.verify(public, message, signature):
            sys.exit(f"sign-feed: the signature of {feed} did not verify (engine {engine.name}); nothing written")
        # no newline: byte for byte what `desk_update::feed::sign_feed` returns (the reader trims either way)
        pathlib.Path(feed + ".sig").write_text(base64.b64encode(signature).decode())
        if not args.quiet:
            print(f"signed {feed} -> {feed}.sig (engine: {engine.name})")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
