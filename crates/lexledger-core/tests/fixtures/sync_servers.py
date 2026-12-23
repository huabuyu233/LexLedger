"""Loopback only. The Rust test owns the temporary directories and process."""
import asyncio
import io
import json
from pathlib import Path
import secrets
import sys
import threading
from wsgiref.simple_server import make_server, WSGIRequestHandler

import asyncssh
from wsgidav.wsgidav_app import WsgiDAVApp

root = Path(sys.argv[1])
password = secrets.token_hex(20)
host = asyncssh.generate_private_key("ssh-ed25519")
client = asyncssh.generate_private_key("ssh-ed25519")


class Auth(asyncssh.SSHServer):
    def password_auth_supported(self):
        return True

    def validate_password(self, username, provided):
        return username == "test" and provided == password

    def public_key_auth_supported(self):
        return True

    def validate_public_key(self, username, key):
        return username == "test" and key == client.convert_to_public()


class Quiet(WSGIRequestHandler):
    def log_message(self, *args):
        pass


async def main():
    dav = WsgiDAVApp({
        "provider_mapping": {"/": str(root / "dav")},
        "http_authenticator": {"accept_basic": True, "accept_digest": False, "default_to_digest": False},
        "simple_dc": {"user_mapping": {"*": {"test": {"password": password}}}},
        "verbose": 0,
        "logging": {"enable": False},
    })
    def bounded(environ, start_response):
        size = int(environ.get("CONTENT_LENGTH") or "0")
        environ["wsgi.input"] = io.BytesIO(environ["wsgi.input"].read(size))
        return dav(environ, start_response)

    web = make_server("127.0.0.1", 0, bounded, handler_class=Quiet)
    threading.Thread(target=web.serve_forever, daemon=True).start()
    ssh = await asyncssh.listen("127.0.0.1", 0, server_factory=Auth, server_host_keys=[host],
                                sftp_factory=lambda channel: asyncssh.SFTPServer(channel, chroot=str(root / "ssh")))
    print(json.dumps(dict(web=web.server_port, ssh=ssh.get_port(), password=password,
                          pin=host.get_fingerprint("sha256"),
                          plain=client.export_private_key("openssh").decode(),
                          encrypted=client.export_private_key("openssh", passphrase=password).decode())), flush=True)
    await asyncio.to_thread(sys.stdin.readline)
    ssh.close()
    web.shutdown()


if sys.platform == "win32":
    asyncio.run(main(), loop_factory=asyncio.SelectorEventLoop)
else:
    asyncio.run(main())
