// Forward only recognized fields from app sync telemetry, never driver output,
// raw folder tags, or server error text. A split or oversized line is not evidence.
export function syncDiagnostics(emit) {
  let pending = '';
  let overflow = false;
  return (chunk) => {
    const lines = chunk.split('\n');
    const tail = lines.pop();
    for (const fragment of lines) {
      if (!overflow && pending.length + fragment.length <= 2048) {
        const line = (pending + fragment).trimEnd();
        const complete = /^\[sync (\d+)\] folder \S+ inbox=(true|false): cursor=(true|false) pages=(\d+) items \+(\d+) -(\d+) new_unread=(\d+) restarted=(true|false) (\d+)ms$/.exec(line);
        const failed = /^\[sync (\d+)\] folder \S+ inbox=(true|false): cursor=(true|false) failed:/.exec(line);
        const startup = /^\[sync (\d+)\] sync-all: first_sync=(true|false)$/.exec(line);
        const discovery = /^\[sync (\d+)\] sync-all: discovered (\d+) folders$/.exec(line);
        const rescan = /^\[sync (\d+)\] rescan folder \S+: pages=(\d+) items \+(\d+)$/.exec(line);
        if (complete) emit({ event: 'folder', at: Number(complete[1]), inbox: complete[2] === 'true',
          cursor: complete[3] === 'true', pages: Number(complete[4]), upserts: Number(complete[5]),
          deletes: Number(complete[6]), newUnread: Number(complete[7]), restarted: complete[8] === 'true', ms: Number(complete[9]) });
        else if (failed) emit({ event: 'folder-failed', at: Number(failed[1]), inbox: failed[2] === 'true', cursor: failed[3] === 'true' });
        else if (startup) emit({ event: 'sync-all', at: Number(startup[1]), firstSync: startup[2] === 'true' });
        else if (discovery) emit({ event: 'discovery', at: Number(discovery[1]), folders: Number(discovery[2]) });
        else if (rescan) emit({ event: 'rescan', at: Number(rescan[1]), pages: Number(rescan[2]), upserts: Number(rescan[3]) });
      }
      pending = '';
      overflow = false;
    }
    if (!overflow && pending.length + tail.length <= 2048) pending += tail;
    else {
      pending = '';
      overflow = true;
    }
  };
}
