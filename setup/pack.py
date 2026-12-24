#!/usr/bin/env python3
"""Puts the files of a program behind the installer: pack.py Setup.exe Name-Setup.exe file [file...]

After the installer itself come the files, each as: length of its name (2 bytes), its name, its length (8 bytes), the
file. The last 16 bytes say where the installer ends (8 bytes) and "KITSETUP". Without them the same program is the
uninstaller, which is how it is left on the PC."""
import os, struct, sys

stub = open(sys.argv[1], "rb").read()
out = bytearray(stub)
for path in sys.argv[3:]:
    name = os.path.basename(path).encode()
    data = open(path, "rb").read()
    out += struct.pack("<H", len(name)) + name + struct.pack("<Q", len(data)) + data
out += struct.pack("<Q", len(stub)) + b"KITSETUP"
open(sys.argv[2], "wb").write(out)
print(sys.argv[2], len(out), "bytes")
