#!/usr/bin/env python3
"""
R2 spike — native Linux WebKitGTK screenshot runner.

Loads the same jobs.json as the Playwright capture, renders each URL in a real
WebKitGTK WebView (GTK3 / WebKit2 4.1), and writes a PNG snapshot per job.

Intended for the disposable container (scripts/docker-webkitgtk.sh), because
this host has no WebKitGTK, no GTK3 and no DISPLAY:

    xvfb-run -a python3 scripts/webkitgtk-snapshot.py artifacts/jobs.json

Environment:
    WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1  required inside the container
    GDK_SCALE=1
"""

import json
import os
import sys
import time

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")

from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
JOBS_PATH = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "artifacts", "jobs.json")
MAX_JOBS = int(os.environ.get("SPIKE_MAX_JOBS", "0") or "0")
DWELL_MS = int(os.environ.get("SPIKE_DWELL_MS", "1800"))
JOB_TIMEOUT_MS = 30000
ENGINE = "webkitgtk"


class Runner:
    def __init__(self, jobs):
        self.jobs = jobs[:MAX_JOBS] if MAX_JOBS else jobs
        self.index = -1
        self.records = []
        self.pending = False
        self.token = 0
        self.current = None
        self.snapshot_scheduled = False
        self.load_failed = None
        self.load_finished_at = None

        self.window = Gtk.Window()
        self.window.set_decorated(False)
        self.window.set_default_size(1600, 900)
        self.window.connect("destroy", Gtk.main_quit)

        self.view = WebKit2.WebView()
        settings = self.view.get_settings()
        settings.set_enable_webgl(False)
        settings.set_enable_page_cache(False)
        settings.set_enable_smooth_scrolling(False)
        settings.set_enable_media(False)
        settings.set_enable_webaudio(False)
        settings.set_javascript_can_open_windows_automatically(False)
        self.view.connect("load-changed", self.on_load_changed)
        self.view.connect("load-failed", self.on_load_failed)

        self.window.add(self.view)
        self.window.show_all()

    def start(self):
        GLib.idle_add(self.next_job)

    def next_job(self):
        self.index += 1
        if self.index >= len(self.jobs):
            self.finish()
            return False
        job = self.jobs[self.index]
        self.token += 1
        # A copy carries its generation, so late callbacks cannot touch the
        # job that happens to be current when they fire.
        self.current = dict(job)
        self.current["token"] = self.token
        self.window.resize(job["width"], job["height"])
        self.load_failed = None
        self.load_finished_at = None
        self.pending = True
        self.snapshot_scheduled = False
        # Let GTK apply the new allocation before loading.
        GLib.timeout_add(150, self.load_job, self.current)
        return False

    def load_job(self, job):
        if job["token"] != self.token:
            return False
        self.view.load_uri(job["url"])
        GLib.timeout_add(JOB_TIMEOUT_MS, self.timeout_job, job)
        return False

    def timeout_job(self, job):
        if job["token"] != self.token or not self.pending:
            return False
        self.record(job, ok=False, error="timeout waiting for load/snapshot")
        self.pending = False
        GLib.idle_add(self.next_job)
        return False

    def on_load_failed(self, _view, _event, uri, error):
        self.load_failed = f"{uri}: {error.message}"
        return False

    def on_load_changed(self, _view, event):
        if event != WebKit2.LoadEvent.FINISHED:
            return
        if not self.pending or self.snapshot_scheduled:
            return
        self.snapshot_scheduled = True
        if self.load_failed:
            self.record(self.current, ok=False, error=self.load_failed)
            self.pending = False
            GLib.idle_add(self.next_job)
            return
        self.load_finished_at = time.time()
        GLib.timeout_add(DWELL_MS, self.take_snapshot, self.current)

    def take_snapshot(self, job):
        if job["token"] != self.token or not self.pending:
            return False
        self.view.get_snapshot(
            WebKit2.SnapshotRegion.VISIBLE,
            WebKit2.SnapshotOptions.NONE,
            None,
            self.on_snapshot,
            job,
        )
        return False

    def on_snapshot(self, _view, result, job):
        if job["token"] != self.token:
            return False
        try:
            surface = self.view.get_snapshot_finish(result)
            if surface is None:
                raise RuntimeError("empty snapshot surface")
            relative = job["out"].replace("{engine}", ENGINE)
            target = os.path.join(ROOT, relative)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            surface.write_to_png(target)
            self.record(job, ok=True, out=target)
        except Exception as error:  # noqa: BLE001
            self.record(job, ok=False, error=str(error))
        self.pending = False
        GLib.timeout_add(100, self.next_job)
        return False

    def record(self, job, ok, out=None, error=None):
        entry = {
            "name": job["name"],
            "kind": job["kind"],
            "fixture": job.get("fixture"),
            "url": job["url"],
            "ok": ok,
        }
        if out:
            entry["out"] = out
        if self.load_failed:
            entry["loadFailed"] = self.load_failed
        if error:
            entry["error"] = error
        self.records.append(entry)

    def finish(self):
        out_dir = os.path.join(ROOT, "artifacts", ENGINE)
        os.makedirs(out_dir, exist_ok=True)
        meta = {
            "engine": ENGINE,
            "status": "done",
            "webkit": {
                "major": WebKit2.get_major_version(),
                "minor": WebKit2.get_minor_version(),
                "micro": WebKit2.get_micro_version(),
            },
            "gtk": {
                "major": Gtk.get_major_version(),
                "minor": Gtk.get_minor_version(),
                "micro": Gtk.get_micro_version(),
            },
            "display": os.environ.get("DISPLAY"),
            "dwellMs": DWELL_MS,
            "jobCount": len(self.jobs),
            "failures": len([record for record in self.records if not record["ok"]]),
            "records": self.records,
            "finishedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        }
        with open(os.path.join(out_dir, "capture.json"), "w", encoding="utf-8") as handle:
            json.dump(meta, handle, indent=2)
            handle.write("\n")
        print(
            f"webkitgtk: {len(self.records) - meta['failures']}/{len(self.records)} captured "
            f"(WebKitGTK {meta['webkit']['major']}.{meta['webkit']['minor']}.{meta['webkit']['micro']})"
        )
        Gtk.main_quit()


def main():
    with open(JOBS_PATH, encoding="utf-8") as handle:
        payload = json.load(handle)
    runner = Runner(payload["jobs"])
    runner.start()
    Gtk.main()


if __name__ == "__main__":
    main()
