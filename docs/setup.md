# Server setup

This guide is for Alpine Linux, for example in a small Proxmox container. On another Linux only the service file differs.
Run the commands as root in the container.

## 1. Install

Build on your computer (see the README), then copy the binary and the two files of `deploy/alpine` to `/root`.

```sh
addgroup -S pagepatrol
adduser -S -D -H -G pagepatrol -h /var/lib/pagepatrol -s /sbin/nologin pagepatrol
install -d -o pagepatrol -g pagepatrol -m 0700 /var/lib/pagepatrol
install -m 0755 /root/pagepatrol /usr/local/bin/pagepatrol
install -m 0755 /root/pagepatrol.initd /etc/init.d/pagepatrol
install -m 0644 /root/pagepatrol.confd /etc/conf.d/pagepatrol
```

Read `/etc/conf.d/pagepatrol`: it explains every setting. The memory cap in it needs cgroup controllers in the container;
delete those lines if there are none.

## 2. Set the password

One password opens the dashboard and approves AI assistants.

```sh
. /etc/conf.d/pagepatrol
/usr/local/bin/pagepatrol set-password
```

A new password ends every session and disconnects every assistant.

## 3. Start

```sh
rc-update add pagepatrol
rc-service pagepatrol start
curl -s http://127.0.0.1:8083/api/health
```

## 4. Make it reachable

The server speaks plain HTTP on the loopback address. Put one of these in front of it:

- **Cloudflare Tunnel:** a public hostname that points to `http://127.0.0.1:8083`. Cloudflare then also sends the
  visitor's address and country. For the city, turn on the managed transform **Add visitor location headers**.
- **A reverse proxy** such as Caddy: it must send `X-Real-IP` and `X-Forwarded-Proto`, and set `X-Real-IP` itself so that a
  visitor cannot choose it. It must also remove `CF-Connecting-IP`, `CF-IPCountry` and `CF-IPCity` that a visitor sends.
  There are no countries and cities then. And it must pass on the `Host` header of the public address, with its port if it
  has one, or the login fails.

Do not put Cloudflare Access in front of the whole hostname: websites and apps must reach `/script.js` and `/api/`.

Then set `PAGEPATROL_PUBLIC_URL`, restart, and check that you can log in on the public address.

## 5. Emails

Alerts about new errors and late jobs, and the weekly report, go out over any mail server with TLS on port 465. Put the
password in a file:

```sh
install -o pagepatrol -g pagepatrol -m 0600 /dev/null /var/lib/pagepatrol/smtp-password
vi /var/lib/pagepatrol/smtp-password
```

Then fill in the `PAGEPATROL_SMTP_*` and `PAGEPATROL_MAIL_*` lines in `/etc/conf.d/pagepatrol`, and restart.

For Cloudflare Email Service the host is `smtp.mx.cloudflare.net`, the user is `api_token`, and the password is an API
token that may send emails.

## Settings

All settings are variables in `/etc/conf.d/pagepatrol`.

| Setting | Meaning | Without it |
| :--- | :--- | :--- |
| `PAGEPATROL_PUBLIC_URL` | The public HTTPS address. Needed for `/mcp` and for links in emails | `/mcp` is off |
| `PAGEPATROL_LISTEN` | The address that the server listens on | `127.0.0.1:8090` |
| `PAGEPATROL_DATA_DIR` | The folder of the database, the password hash, and the backups | `/var/lib/pagepatrol` |
| `PAGEPATROL_TZ` | The time zone of the days in emails | `UTC` |
| `PAGEPATROL_MAX_DB_MB` | Above this size, errors are only counted | `1024` |
| `PAGEPATROL_SMTP_HOST`, `_PORT`, `_USER`, `_PASSWORD_FILE` | The mail server. The port is `465` without a value | No emails |
| `PAGEPATROL_MAIL_FROM`, `PAGEPATROL_MAIL_TO` | Who sends the emails, and who gets them | Needed with a mail server |
| `PAGEPATROL_DEFAULT_SITE` | The website of calls to older addresses, such as `/api/views`, that name none | `risanb.com` |

## Update

```sh
cp /usr/local/bin/pagepatrol /usr/local/bin/pagepatrol.prev
install -m 0755 /root/pagepatrol /usr/local/bin/pagepatrol
rc-service pagepatrol restart
```

To go back, install `pagepatrol.prev`. A new version may change the database, so take a backup first.

## Backups

Every day at 03:00 UTC a copy of the database goes to `/var/lib/pagepatrol/backups`. The two newest stay. Copy them to
another machine, or back up the whole container. For a copy right now:

```sh
su -s /bin/sh pagepatrol -c '. /etc/conf.d/pagepatrol; /usr/local/bin/pagepatrol backup /var/lib/pagepatrol/now.db'
```

To restore: stop the service, move `pagepatrol.db`, `pagepatrol.db-wal` and `pagepatrol.db-shm` away, put the copy in
place as `pagepatrol.db` with the owner `pagepatrol`, and start.

## Bring over the data of PagePulse or Ooops!

An import takes all of a file or nothing. It refuses when there is data of that app already, so start with a new, empty
PagePatrol and add no sites before.

1. Stop new data for the old apps: remove the domains and routes of their Workers in Cloudflare. What is sent during the
   move is lost.
2. Export each D1 database as SQL, to `/root/pagepulse.sql` and `/root/ooops.sql`.
3. Write the script, and run it. With only one of the two apps, name only that one.

```sh
apk add sqlite
cat > /root/import.sh <<'EOF'
set -eu
cd /var/lib/pagepatrol
for app in "$@"; do
  rm -f "old-$app.db"
  sqlite3 -bail "old-$app.db" < "/root/$app.sql"
  chown pagepatrol:pagepatrol "old-$app.db"
  chmod 0600 "old-$app.db"
done
for app in "$@"; do
  su -s /bin/sh pagepatrol -c ". /etc/conf.d/pagepatrol; /usr/local/bin/pagepatrol import /var/lib/pagepatrol/old-$app.db"
done
EOF

rc-service pagepatrol stop
sh /root/import.sh pagepulse ooops
```

4. Compare the printed row counts with the old apps. Only when they are right, start the service:

```sh
rc-service pagepatrol start
```

5. Give the host names of the old apps to PagePatrol, as in [step 4](#4-make-it-reachable).

The script stops at the first failure, and the service stays stopped. When the first import worked and the second did not,
fix the problem and run `sh /root/import.sh ooops`. At the end, delete the `old-*.db` and `.sql` files: they hold the same
data. To start again from nothing, stop the service, move `pagepatrol.db`, `pagepatrol.db-wal` and `pagepatrol.db-shm`
away, and run the script again.
