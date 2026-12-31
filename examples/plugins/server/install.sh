#!/bin/sh
# Runs once, in the plugin's own folder, after somebody approved it. A real one would fetch
# packages or compile; this one only checks that the program can be read by Python.
set -e
python3 -m py_compile server.py
echo "built"
