# Setup

This guide is for Alpine Linux, for example in a small Proxmox container. On another Linux only the service file differs.
Run the commands as root in the container.

## 1. Install

Build on your computer (see the README), then copy the binary and the two files of `deploy/alpine` to `/root`.

```sh
addgroup -S pagepulse
adduser -S -D -H -G pagepulse -h /var/lib/pagepulse -s /sbin/nologin pagepulse
install -d -o pagepulse -g pagepulse -m 0700 /var/lib/pagepulse
install -m 0755 /root/pagepulse /usr/local/bin/pagepulse
install -m 0755 /root/pagepulse.initd /etc/init.d/pagepulse
install -m 0644 /root/pagepulse.confd /etc/conf.d/pagepulse
```

Read `/etc/conf.d/pagepulse`: it explains every setting. The memory cap in it needs cgroup controllers in the container;
delete those lines if there are none.

## 2. Set the password

One password opens the dashboard and approves AI assistants.

```sh
. /etc/conf.d/pagepulse
/usr/local/bin/pagepulse set-password
```

A new password ends every session and disconnects every assistant.

## 3. Start

```sh
rc-update add pagepulse
rc-service pagepulse start
curl -s http://127.0.0.1:8083/api/health
```

## 4. Make it reachable

The server speaks plain HTTP on the loopback address. Put one of these in front of it:

- **Cloudflare Tunnel:** a public hostname that points to `http://127.0.0.1:8083`. Cloudflare then also sends the
  visitor's address and country. For the city, turn on the managed transform **Add visitor location headers**.
- **A reverse proxy** such as Caddy: it must send `X-Real-IP` and `X-Forwarded-Proto`, and set `X-Real-IP` itself so that a
  visitor cannot choose it. It must also remove `CF-Connecting-IP`, `CF-IPCountry` and `CF-IPCity` that a visitor sends.
  There are no countries and cities then.

Do not put Cloudflare Access in front of the whole hostname: websites and apps must reach `/script.js` and `/api/`.

Then set `PAGEPULSE_PUBLIC_URL` and restart.

## 5. Emails

Alerts about new errors and late jobs, and the weekly report, go out over any mail server with TLS on port 465. Put the
password in a file:

```sh
install -o pagepulse -g pagepulse -m 0600 /dev/null /var/lib/pagepulse/smtp-password
vi /var/lib/pagepulse/smtp-password
```

For Cloudflare Email Service the host is `smtp.mx.cloudflare.net`, the user is `api_token`, and the password is an API
token that may send emails.

## Update

```sh
cp /usr/local/bin/pagepulse /usr/local/bin/pagepulse.prev
install -m 0755 /root/pagepulse /usr/local/bin/pagepulse
rc-service pagepulse restart
```

To go back, install `pagepulse.prev`. A new version may change the database, so take a backup first.

## Backups

Every day at 03:00 UTC a copy of the database goes to `/var/lib/pagepulse/backups`. The two newest stay. Copy them to
another machine, or back up the whole container. For a copy right now:

```sh
su -s /bin/sh pagepulse -c '. /etc/conf.d/pagepulse; pagepulse backup /var/lib/pagepulse/now.db'
```

To restore: stop the service, move `pagepulse.db`, `pagepulse.db-wal` and `pagepulse.db-shm` away, put the copy in
place as `pagepulse.db` with the owner `pagepulse`, and start.

## Bring over the data of PagePulse or Ooops!

Export the D1 database as SQL, make a SQLite file of it, and import that into a new, empty Pagepulse. Import both files,
in any order. The import changes nothing that is there already.

```sh
sqlite3 old.db < export.sql
rc-service pagepulse stop
su -s /bin/sh pagepulse -c '. /etc/conf.d/pagepulse; pagepulse import /var/lib/pagepulse/old.db'
rc-service pagepulse start
```
