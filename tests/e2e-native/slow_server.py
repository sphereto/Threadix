import http.server, socketserver, time, os, sys
ROOT=os.path.join(os.path.dirname(__file__),"site")
class H(http.server.SimpleHTTPRequestHandler):
    def __init__(s,*a,**k): super().__init__(*a,directory=ROOT,**k)
    def log_message(s,*a): pass
    def do_GET(s):
        if s.path.startswith("/slow.bin"):
            total=24*1024*1024; chunk=1024*1024
            s.send_response(200); s.send_header("Content-Type","application/octet-stream")
            s.send_header("Content-Length",str(total)); s.send_header("Content-Disposition",'attachment; filename="slow-dataset.bin"'); s.end_headers()
            for _ in range(total//chunk):
                s.wfile.write(b"x"*chunk); s.wfile.flush(); time.sleep(0.35)
            return
        super().do_GET()
class T(socketserver.ThreadingMixIn, http.server.HTTPServer): daemon_threads=True
T(("127.0.0.1",8743),H).serve_forever()
