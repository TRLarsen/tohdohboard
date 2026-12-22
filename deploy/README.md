# Automatic deploys

Every merge to `main` that passes the checks publishes a [release](https://github.com/TRLarsen/tohdohboard/releases) with the server and the built web app. A systemd timer on your server looks for a new one every 5 minutes, so nothing connects in to your server and pull requests never run on it.

For each new release, [`tohdoh_deploy.py`](tohdoh_deploy.py) checks the download, stops the server, backs up the board, starts the new version and checks that it responds. If it doesn't, the script goes back to the previous version and skips that release from then on.

## Install

Needs Ubuntu 24.04 on x86-64. Rust and Node.js aren't needed on the server.

1. While this repository is private, create a [fine-grained token](https://github.com/settings/personal-access-tokens/new) that can only read this repository's contents, and save it on the server:

   ```bash
   sudo mkdir -p /etc/tohdohboard
   sudo install -m 600 /dev/null /etc/tohdohboard/github-token
   sudo nano /etc/tohdohboard/github-token
   ```

   Once the repository is public, delete the file and the token.

2. If pm2 runs the old server or web app, remove both. `pm2 list` shows their names:

   ```bash
   pm2 delete <name>
   pm2 save
   ```

3. From a clone of this repository, as the user whose home directory holds the board (`~/.tohdohboard`):

   ```bash
   sudo python3 deploy/tohdoh_deploy.py install
   ```

The board is then at `http://<your-server>:3001`. The installer:

- creates `/opt/tohdohboard`, which holds the releases and backups;
- creates the `tohdohboard-server` service, replacing one with that name, and the `tohdohboard-update` service and timer;
- sets `web_dir` in `~/.config/tohdohboard/config.toml`.

If the first release doesn't start, it puts the previous service and config back.

## Everyday use

| To | Run |
|---|---|
| See recent updates | `journalctl -u tohdohboard-update` |
| See the server's log | `journalctl -u tohdohboard-server` |
| Update now | `sudo systemctl start tohdohboard-update` |
| Pause updates | `sudo systemctl disable --now tohdohboard-update.timer` |
| Resume updates | `sudo systemctl enable --now tohdohboard-update.timer` |
| Retry a release that failed | `sudo rm /opt/tohdohboard/failed`, then update |

The last 20 backups are in `/opt/tohdohboard/backups`. Restoring one is up to you, because it discards later changes: stop the server, copy the files to `~/.tohdohboard`, make sure your user owns them, and start it again.

The script doesn't update itself. After changing it, pull the change on the server and run the install command again.
