#!/usr/bin/env python3
"""Minimal SMTP sink for tests: stores each message as JSON lines in $SINK_FILE (stdlib only)."""
import asyncio, json, os, sys
OUT = os.environ.get("SINK_FILE", "/tmp/smtp_sink.jsonl")
PORT = int(os.environ.get("SINK_PORT", "2525"))

async def handle(reader, writer):
    async def send(line): writer.write((line + "\r\n").encode()); await writer.drain()
    await send("220 sink ready")
    rcpt, mail_from = [], None
    while True:
        line = (await reader.readline()).decode(errors="replace").rstrip("\r\n")
        if not line: break
        cmd = line.upper()
        if cmd.startswith(("EHLO", "HELO")): await send("250 sink")
        elif cmd.startswith("MAIL FROM"): mail_from = line[10:]; rcpt = []; await send("250 ok")
        elif cmd.startswith("RCPT TO"): rcpt.append(line[8:].strip().strip("<>")); await send("250 ok")
        elif cmd == "DATA":
            await send("354 end with .")
            data = []
            while True:
                l = (await reader.readline()).decode(errors="replace")
                if l in (".\r\n", ".\n"): break
                data.append(l)
            with open(OUT, "a") as f: f.write(json.dumps({"from": mail_from, "to": rcpt, "data": "".join(data)}) + "\n")
            await send("250 queued")
        elif cmd == "QUIT": await send("221 bye"); break
        else: await send("250 ok")
    writer.close()

async def main():
    server = await asyncio.start_server(handle, "127.0.0.1", PORT)
    async with server: await server.serve_forever()

asyncio.run(main())
