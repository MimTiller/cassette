# RWND for Windows and Linux

The web app in a window of its own (Electron). It shows what is on rwnd.chat, so a release of the site reaches it at the next
reload; only changes in this folder need a release of the app.

    npm ci && npm start                      # run it; RWND_URL=https://… for another server
    npm run dist                             # build for this system, into dist/

## Releases and updates

A tag builds both apps on GitHub (`.github/workflows/desktop.yml`) and puts them in a draft release. Publishing that is what
lets people have it: installed apps look at the repository's latest release when they start and every four hours, fetch a newer
one, and put it in place when they are quit, or at once with "Restart to update" in the tray menu.

The Windows installer is not signed, so Windows warns about it the first time.
