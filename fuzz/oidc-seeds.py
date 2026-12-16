#!/usr/bin/env python3
"""Writes SYNTHETIC seed inputs for the lp-oidc fuzz targets (campaign.sh calls this).

Usage: python3 -I fuzz/oidc-seeds.py <target> <corpus-dir>

The seeds are generated, not committed: they contain JWT-shaped strings that the secret scan
(gitleaks rule `jwt`) would flag, and .gitleaks.toml never allowlists whole files. All "key"
and "signature" bytes are SHA-256 outputs of fixed labels: no real key, token or provider.
Prints the number of files written.
"""
import base64
import hashlib
import json
import pathlib
import sys


def b64(b: bytes) -> str:
    return base64.urlsafe_b64encode(b).rstrip(b"=").decode()


def det(label: str, n: int) -> bytes:
    out = b""
    i = 0
    while len(out) < n:
        out += hashlib.sha256(f"{label}/{i}".encode()).digest()
        i += 1
    return out[:n]


def resp(body: bytes, ctype: str = "application/json", chunked: bool = False, length: bool = True) -> bytes:
    h = b"HTTP/1.1 200 OK\r\nContent-Type: " + ctype.encode() + b"\r\n"
    if chunked:
        mid = len(body) // 2
        enc = b"".join(f"{len(p):x}\r\n".encode() + p + b"\r\n" for p in (body[:mid], body[mid:]) if p)
        return h + b"Transfer-Encoding: chunked\r\n\r\n" + enc + b"0\r\n\r\n"
    if length:
        h += f"Content-Length: {len(body)}\r\n".encode()
    return h + b"\r\n" + body


ISSUER = "https://idp.example.test"
DISCOVERY = json.dumps(
    {
        "issuer": ISSUER,
        "authorization_endpoint": ISSUER + "/authorize",
        "token_endpoint": ISSUER + "/token",
        "jwks_uri": ISSUER + "/jwks",
        "end_session_endpoint": ISSUER + "/logout?x=1",
        "code_challenge_methods_supported": ["S256"],
        "id_token_signing_alg_values_supported": ["ES256", "RS256", "EdDSA"],
    },
    separators=(",", ":"),
).encode()
CLAIMS = {
    "iss": ISSUER, "aud": "logicproof", "sub": "user-1", "nonce": "n-0S6_WzA2Mj",
    "iat": 1765000000, "exp": 1765000300, "auth_time": 1764999990, "name": "Synthetic User",
}


def seeds(target: str) -> dict[str, bytes]:
    s: dict[str, bytes] = {}
    if target == "oidc_http_response":
        # Byte 0: bit 0 = eof, bits 1-2 = body-limit index (3 = 1 MiB).
        token_body = json.dumps({"access_token": "at", "token_type": "Bearer", "id_token": "e30.e30.AA"}).encode()
        for name, data in [
            ("cl-json", resp(DISCOVERY)),
            ("chunked", resp(token_body, chunked=True)),
            ("eof-body", resp(b'{"error":"invalid_grant"}', length=False)),
            ("204", b"HTTP/1.1 204 No Content\r\nServer: x\r\n\r\n"),
            ("chunk-ext", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4;ext=1\r\nWiki\r\n0\r\nTrailer: x\r\n\r\n"),
        ]:
            s[f"{name}-eof"] = bytes([0b111]) + data
            s[name] = bytes([0b110]) + data
    elif target == "oidc_discovery":
        s["http"] = resp(DISCOVERY)
        s["http-chunked"] = resp(DISCOVERY, ctype="application/json; charset=utf-8", chunked=True)
        s["json"] = DISCOVERY
        s["url-v6"] = b"https://[::1]:8443/a?b=c"
        s["url-loopback"] = b"http://127.0.0.1:8080/sso/callback"
    elif target == "oidc_jws":
        # Byte 0 = 0x80: every algorithm allowed.
        for alg, siglen in [("ES256", 64), ("ES384", 96), ("RS256", 256), ("PS256", 256), ("EdDSA", 64)]:
            hdr = {"alg": alg, "kid": "k1", "typ": "JWT"}
            tok = ".".join([b64(json.dumps(hdr).encode()), b64(json.dumps(CLAIMS).encode()), b64(det(alg, siglen))])
            s[alg] = b"\x80" + tok.encode()
        s["none-refused"] = b"\x80" + (b64(b'{"alg":"none"}') + "." + b64(b"{}") + ".").encode()
        s["claims"] = b"\x80" + json.dumps({**CLAIMS, "aud": ["logicproof", "other"], "azp": "logicproof"}).encode()
    elif target == "oidc_jwks":
        keys = [
            {"kty": "EC", "crv": "P-256", "kid": "k1", "use": "sig", "alg": "ES256", "x": b64(det("x256", 32)), "y": b64(det("y256", 32))},
            {"kty": "EC", "crv": "P-384", "kid": "k2", "x": b64(det("x384", 48)), "y": b64(det("y384", 48))},
            {"kty": "RSA", "kid": "k3", "key_ops": ["verify"], "n": b64(b"\xc1" + det("n", 255)), "e": "AQAB"},
            {"kty": "OKP", "crv": "Ed25519", "kid": "k4", "x": b64(det("ed", 32))},
            {"kty": "RSA", "use": "enc", "n": "AQAB", "e": "AQAB"},
        ]
        s["mixed"] = json.dumps({"keys": keys}).encode()
        s["empty"] = b'{"keys":[]}'
    return s


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    out = pathlib.Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    s = seeds(sys.argv[1])
    for name, data in sorted(s.items()):
        (out / f"seed-{name}").write_bytes(data)
    print(len(s))
    return 0


if __name__ == "__main__":
    sys.exit(main())
