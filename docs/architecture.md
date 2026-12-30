# How it is built

One process, one SQLite file, one thread for almost everything.

```
website  --/script.js, /api/v1/*-->  traffic  \
app      --/api/ingest----------->   errors    >  pagepatrol.db
owner    --/dashboard, /mcp------>   both     /
```

- `src/traffic`: page views to reports, the public page, the weekly and spike emails.
- `src/errors`: events to issues, source maps, alerts, jobs, cleanup.
- `src/uptime`: one check a minute of each website that the owner chose, outages, and their emails.
- `src/auth.rs`: the owner's password and session. `state.json` holds the password hash and the tokens of assistants.
- `src/mcp.rs`: the tools for assistants. They ask the dashboard API inside the process.
- `src/server.rs`: which address goes where, what needs a login, and the clock for scheduled work.
- `web/`: the dashboard (Vue). `build.rs` puts the built files into the binary, compressed.

## Memory

Memory is the main constraint, so these rules decide many details:

- **A connection serves one request.** No idle connection keeps buffers. At most 64 are open at once.
- **Short database work runs on the main thread** on one connection with a cache of 512 KB. A write takes far less than a
  millisecond, so nothing waits long.
- **A report gets its own thread and connection, one at a time.** Both end with the report, and so does their memory.
  Large sorts go to a temporary file. A report stops when the browser no longer waits for it.
- **SQLite calls small functions of the program** to name the source of a view (`src/traffic/sources.rs`), and to find the
  value that three of four views reach (`src/traffic/speed.rs`). As plain SQL, the list of known websites made a report
  several times slower.
- **The web files are never unpacked.** The kernel reads them from the binary and drops them again when it needs room.
- **Nothing is cached without a fixed bound.** The rate limits keep at most 65,536 entries, one for
  each address and kind of request, and forget them each minute.
- **A check of a website keeps nothing.** At most 13 run at once, each on a new connection, and it reads only the start of
  the answer. The day has one row with its counts, not one for each check.
- **mimalloc** gives freed memory back at once (`src/main.rs`), and no large pages are used.

`scripts/measure.sh` shows the result. "Own" memory is what the process really takes from the others. File pages are a
cache that the kernel can drop.
