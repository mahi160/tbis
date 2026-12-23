"""Ticket 20 verification only: fake Jellyfin (HTTP) and fake GitHub releases (HTTPS)."""
import hashlib, json, os, ssl, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

evidence, update_zip, cert, key = sys.argv[1:5]
MOVIE = {"Id": "m1", "Name": "Fixture Movie", "Type": "Movie", "ProductionYear": 2024}
ASSET = "tbis-99.0.0-windows-x86_64.zip"


def mode():
    try:
        with open(os.path.join(evidence, "mode")) as f:
            return f.read().strip()
    except OSError:
        return ""


def set_mode(value):
    with open(os.path.join(evidence, "mode"), "w") as f:
        f.write(value)


def release(tag):
    with open(update_zip, "rb") as f:
        digest = hashlib.sha256(f.read()).hexdigest()
    return {"tag_name": tag, "prerelease": False, "tarball_url": "http://x/t", "zipball_url": "http://x/z",
            "assets": [{"name": ASSET, "browser_download_url": "http://127.0.0.1:18096/update.zip",
                        "digest": "sha256:" + digest}]}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def reply(self, status, body=b"", ctype="application/json"):
        if not isinstance(body, bytes):
            body = json.dumps(body).encode()
        with open(os.path.join(evidence, "requests.log"), "a") as f:
            f.write("%.1f %s %s %s %s | %s\n" % (time.time(), self.server.server_port, self.command,
                    self.path.split("secret=")[0], status, self.headers.get("Authorization", "-")))
        self.send_response(status)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def do_DELETE(self):
        self.reply(204)

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0) or 0))
        path = self.path.split("?")[0]
        if path == "/Users/AuthenticateByName":
            data = json.loads(body)
            if data["Pw"] != "fake-password":
                return self.reply(401)
            return self.reply(200, {"AccessToken": "fake-token-" + data["Username"],
                                    "User": {"Id": "id-" + data["Username"], "Name": data["Username"]}})
        if path == "/QuickConnect/Initiate":
            return self.reply(200, {"Secret": "fake-secret", "Code": "123456", "Authenticated": False})
        return self.reply(204)

    def do_HEAD(self):
        self.do_GET()

    def do_GET(self):
        path = self.path.split("?")[0]
        if path == "/repos/mahi160/tbis/releases":
            return self.reply(200, [release("v99.0.0" if mode() == "update" else "v0.0.1")])
        if path.startswith("/repos/mahi160/tbis/releases/tags/"):
            return self.reply(200, {"body": "Verification fixture release."})
        if path == "/update.zip":
            set_mode("")  # offer it once, so the relaunched app is not prompted again
            with open(update_zip, "rb") as f:
                return self.reply(200, f.read(), "application/zip")
        if path == "/System/Info/Public":
            return self.reply(200, {"Version": "10.10.0"})
        if path == "/Users/Public":
            return self.reply(200, [])
        if path == "/QuickConnect/Connect":
            return self.reply(200, {"Authenticated": False, "Secret": "fake-secret", "Code": "123456"})
        if path == "/UserViews":
            return self.reply(200, {"Items": [{"Id": "lib", "Name": "Movies", "CollectionType": "movies"}]})
        if path == "/UserItems/Resume":
            return self.reply(200, {"Items": [MOVIE]})
        if "/Images/" in path:
            return self.reply(404)
        return self.reply(200, {"Items": [], "TotalRecordCount": 0})


http = ThreadingHTTPServer(("127.0.0.1", 18096), Handler)
https = ThreadingHTTPServer(("127.0.0.1", 443), Handler)
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(cert, key)
https.socket = context.wrap_socket(https.socket, server_side=True)
threading.Thread(target=https.serve_forever, daemon=True).start()
http.serve_forever()
