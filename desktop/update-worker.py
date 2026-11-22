#!/usr/bin/python3 -I
"""Fixed service entry point for an already confirmed root-private update."""
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from updates import apply

if len(sys.argv) != 2:
    raise SystemExit('One staged update identifier is required')
apply(sys.argv[1])
