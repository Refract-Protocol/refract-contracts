#!/usr/bin/env python3
"""Check local cross-references and external links in markdown files across the repository.

Usage:
    python3 scripts/check_links.py [PATH] [--skip-external]

Scope:
- Verifies that all local relative links (e.g. ./CODE_OF_CONDUCT.md, ./SECURITY.md) exist.
- Verifies external URLs syntax and reachability when network is available.
- When PATH is given, only that markdown file or directory is scanned; otherwise the
  whole repository is scanned.

A single malformed URL is reported as a broken link (with its source file) and
does not abort the run.  The checker exits non-zero when any link — malformed
or unreachable — is reported.
"""

import argparse
import os
import re
import sys
import urllib.request
import urllib.error

LINK_PATTERN = re.compile(r'\[([^\]]+)\]\(([^)\s]+)(?:\s+"[^"]*")?\)')


def check_local_link(source_file, target):
    target_clean = target.split('#')[0].split('?')[0]
    if not target_clean:
        return True

    source_dir = os.path.dirname(os.path.abspath(source_file))
    target_path = os.path.normpath(os.path.join(source_dir, target_clean))
    return os.path.exists(target_path)


def check_external_link(url, timeout=5):
    try:
        req = urllib.request.Request(
            url,
            headers={"User-Agent": "Mozilla/5.0 (compatible; RefractLinkChecker/1.0)"}
        )
    except ValueError as exc:
        return False, f"Malformed URL: {exc}"
    try:
        with urllib.request.urlopen(req, timeout=timeout) as response:
            return 200 <= response.status < 400, None
    except urllib.error.HTTPError as e:
        if e.code in (403, 405, 429):
            return True, None
        return False, f"HTTP {e.code}"
    except urllib.error.URLError as e:
        # If offline or getaddrinfo fails, don't fail on network-isolated environments
        if "getaddrinfo failed" in str(e.reason) or "Name or service not known" in str(e.reason):
            return True, f"Skipped (DNS/Network unavailable: {e.reason})"
        return False, str(e.reason)
    except Exception as e:
        return False, str(e)


def iter_markdown_files(scan_path):
    if os.path.isfile(scan_path):
        if scan_path.endswith(".md"):
            yield scan_path
        return
    for root, dirs, files in os.walk(scan_path):
        dirs[:] = [d for d in dirs if d not in {".git", "target", "dist", "node_modules", "test_snapshots"}]
        for f in files:
            if f.endswith(".md"):
                yield os.path.join(root, f)


def main():
    parser = argparse.ArgumentParser(description="Check markdown links.")
    parser.add_argument("path", nargs="?", help="Optional markdown file or directory to scan (defaults to the whole repository)")
    parser.add_argument("--skip-external", action="store_true", help="Skip checking external links")
    args = parser.parse_args()

    repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
    scan_path = os.path.abspath(args.path) if args.path else repo_root
    if not os.path.exists(scan_path):
        print(f"Path does not exist: {scan_path}", file=sys.stderr)
        sys.exit(2)

    broken_links = []
    checked_external = {}

    print(f"Checking markdown links across {scan_path}...")

    for file_path in iter_markdown_files(scan_path):
        rel_path = os.path.relpath(file_path, repo_root)

        with open(file_path, "r", encoding="utf-8") as fp:
            content = fp.read()

        for match in LINK_PATTERN.finditer(content):
            label, target = match.group(1), match.group(2)
            if not target or target.startswith(("mailto:", "javascript:", "#")):
                continue

            line_no = content.count("\n", 0, match.start()) + 1

            if target.startswith(("http://", "https://")):
                if args.skip_external:
                    continue
                if target not in checked_external:
                    try:
                        ok, info = check_external_link(target)
                    except Exception as exc:  # noqa: BLE001 - malformed URL or parse error
                        checked_external[target] = (False, f"Malformed URL: {exc}")
                        broken_links.append((rel_path, line_no, target, f"Malformed URL: {exc}"))
                        continue
                    checked_external[target] = (ok, info)
                    if info:
                        print(f"  [URL] {target}: {info}")
                else:
                    ok, info = checked_external[target]

                if not ok:
                    broken_links.append((rel_path, line_no, target, info or "Unreachable"))
            else:
                if not check_local_link(file_path, target):
                    broken_links.append((rel_path, line_no, target, "Local file does not exist"))

    if broken_links:
        print(f"\nFound {len(broken_links)} broken link(s):")
        for src, line_no, target, reason in broken_links:
            print(f"  {src}:{line_no}: {target} ({reason})")
        sys.exit(1)
    else:
        print("All markdown cross-references and links verified successfully!")
        sys.exit(0)


if __name__ == "__main__":
    main()
