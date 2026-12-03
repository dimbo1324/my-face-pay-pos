# -----------
# entry point
# -----------
import sys

from facepay_briefing.cli import main

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
