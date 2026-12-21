#!/usr/bin/env python3
"""Taps the system dialogs the probe opens, so that `scripts/android_device_test.sh --interactive` needs no person.

Every poll dumps the screen with uiautomator and taps the first node that matches a rule (resource id first, then the button text, any of the
languages listed). The rules are ordered: the folder confirmation comes before the file rows, so the directory chooser is confirmed and the file
chooser gets its first file. Run it as `python3 -I scripts/android_auto_tap.py [--seconds N] [--back-only]` (back-only just closes the share sheets, the dialogs are left to a person); it prints one line per tap.
"""

import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

POLL_SECONDS = 1.5
DEFAULT_SECONDS = 420
DUMP_PATH = "/sdcard/auto_tap_window.xml"
BOUNDS = re.compile(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]")

# (name, resource-id suffix or None, text regex or None); the first rule with a visible match is tapped.
RULES = [
    ("permission allow", "permission_allow_button", None),
    ("permission allow while using", "permission_allow_foreground_only_button", None),
    ("use this folder", "button_use_this_folder", r"(?i)^use this folder$"),
    ("folder access allow", None, r"(?i)^allow$"),
    ("choose first file", "item_root", None),
]
FILE_ROW_ID = "item_root"
# What the share cases leave on screen: BACK closes it, the probe itself is never covered by anything else.
BACK_ON_IDS = ("com.android.intentresolver:id/", "android:id/chooser_")
SKIP_TEXT = re.compile(r"(?i)^(recent|downloads|images|videos|audio|documents)$")


def adb(*args: str) -> str:
    return subprocess.run(["adb", *args], capture_output=True, text=True, check=False).stdout


def screen() -> list[ET.Element]:
    adb("shell", "uiautomator", "dump", DUMP_PATH)
    xml = adb("exec-out", "cat", DUMP_PATH)
    try:
        return list(ET.fromstring(xml).iter("node"))
    except ET.ParseError:
        return []


def centre(node: ET.Element) -> tuple[int, int] | None:
    found = BOUNDS.match(node.get("bounds", ""))
    if not found:
        return None
    left, top, right, bottom = map(int, found.groups())
    return (left + right) // 2, (top + bottom) // 2


def find(nodes: list[ET.Element], resource_id: str | None, text: str | None) -> ET.Element | None:
    for node in nodes:
        by_id = resource_id is not None and node.get("resource-id", "").endswith(resource_id)
        by_text = text is not None and re.search(text, node.get("text", ""))
        if (by_id or by_text) and node.get("enabled") == "true":
            return node
    return None


def main() -> None:
    back_only = "--back-only" in sys.argv
    seconds = DEFAULT_SECONDS
    if "--seconds" in sys.argv:
        seconds = int(sys.argv[sys.argv.index("--seconds") + 1])
    deadline = time.monotonic() + seconds
    last = ""
    while time.monotonic() < deadline:
        nodes = screen()
        if any(node.get("resource-id", "").startswith(BACK_ON_IDS) for node in nodes):
            adb("shell", "input", "keyevent", "KEYCODE_BACK")
            time.sleep(POLL_SECONDS)
            continue
        if back_only:
            time.sleep(POLL_SECONDS)
            continue
        for name, resource_id, text in RULES:
            node = find(nodes, resource_id, text)
            point = centre(node) if node is not None else None
            if point is None:
                continue
            if resource_id == FILE_ROW_ID and node is not None and SKIP_TEXT.match(node.get("text", "")):
                continue
            adb("shell", "input", "tap", str(point[0]), str(point[1]))
            if name != last:
                print(f"auto tap: {name} at {point}", flush=True)
            last = name
            break
        time.sleep(POLL_SECONDS)


if __name__ == "__main__":
    main()
