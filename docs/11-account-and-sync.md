# Your account and sync

Signing in to an Artemis AV account is up to you: Quiver works the same without one. Signed in, with sync turned on, Quiver keeps your graphics, scenes, pictures and teams in your account, and every computer you sign in on gets them. Build the show at home on a laptop, and it's waiting on the computer at the gym. Your account also keeps a copy of all of it off the computer, in case something happens to the computer.

![The account in Settings: signed in, with sync on](images/account-sync.png)

## Signing in

1. On the **Settings** tab, under **Your Artemis AV account**, choose **Sign in…**.
2. Your browser opens artemis-av.com. Sign in there the way you always do (with your password, a passkey or Google), or make an account if you don't have one yet. It's free.
3. The page shows which computer is asking and a code. Check that it's the code Quiver shows, then choose **Allow**.

![Signing in: the code to compare with the website's](images/account-sign-in.png)

Quiver shows your name, and it's signed in. Quiver never sees your password: the website gives this computer a key of its own, which is only good for syncing. You can take it back any time from your account page.

If the page didn't open, choose **Open the page again**, or go to `artemis-av.com/link` on any device and type the code. The code works for 15 minutes; after that, choose **Sign in…** again for a new one. Only choose **Allow** for a sign-in you started yourself, just now.

## Turning on sync

Sync stays off until you turn it on, on each computer. Turn on **Sync this Mac with your account** (**this PC** on Windows), then choose what this computer syncs:

- **Graphics, templates and pictures**: the rundown and the buttons (what each graphic says, its Take ID, its channel and layer), the scorebug's settings, every scene you've made or changed in the designer, and the pictures your graphics use.
- **Teams, logos and the scorebug's look**: the teams' names, colors and logos, the sport, the caption, where the scorebug sits and how big it is, what it shows (fouls, the shot clock), and the game's rules (period length, the bonus, timeouts).

Some things always stay on each computer: the outputs (and their stream keys), the phone link, the scoreboard reader, the [roster spreadsheets](02-game-day.md#rosters-from-a-spreadsheet) linked to the teams, and the game itself, which is the score, the clock and what's on air.

**Two computers at two games at once?** Untick **Teams, logos and the scorebug's look** on one of them, so each keeps its own teams. They can still share graphics.

The line under the switch says how it's going: when it last synced, and how much of your account's space is used. **Sync now** syncs right away.

## How sync works

- What you change goes to your account a couple of seconds after you change it, and your other computers pick it up within half a minute (or straight away, with **Sync now** there).
- A graphic that's on air changes on air when it's changed on another computer, just as when you change it here.
- Deleting a graphic or a scene on one computer deletes it on the others.
- With no internet (at a gym, say), Quiver works the same. The line under the switch says it can't reach artemis-av.com, and Quiver syncs once it can.

**The first sync.** The first time a computer syncs, what's on it and what's in your account are put together, and nothing is deleted. Graphics that are on both are kept once. If both have teams set up, your account's are used. To be safe, Quiver first copies its settings and scenes into the settings folder, under `Before sync` (**Settings → This Mac → Show settings folder**, or **This PC** on Windows).

**Changed on two computers at once.** Changes to different graphics are all kept. If the same graphic changed on both computers, the version that reached your account first stays, and the other is kept right after it, with "(copy)" after its name, so nothing is lost. The same goes for a scene changed in the designer on both. For the teams, the version in your account wins.

## Space

Each account keeps up to 250 MB, which is plenty for a season's graphics. Pictures take most of it. If it fills up, Quiver says so: remove pictures you don't use from the `media` folder (**Settings → This Mac → Show settings folder**, or **This PC** on Windows), and they're removed from your account and your other computers too.

## Signing out

- Turn off **Sync this Mac with your account** (**this PC** on Windows) to stop syncing this computer for now. **Sign out** signs this computer out. Either way, everything on this computer stays on it.
- Your account page on artemis-av.com lists every computer Quiver is signed in on, with **Sign out** for each: for a computer that's lost or sold, say.
- Changing your password signs Quiver out on every computer, too. Sign in again on each one: sync carries on where it left off.
- **Delete the library** on your account page deletes what Quiver keeps in your account, and signs Quiver out on all your computers so none of them puts it straight back. Each computer keeps everything it has. Deleting your account deletes the library too.

## What's sent

Only what's listed under [Turning on sync](#turning-on-sync), and only once you turn sync on. Your outputs, stream keys, the phone link and the reader's settings are never sent. Only you can get to what's in your account. The website's [privacy page](https://artemis-av.com/privacy/) has the details.

## Troubleshooting

### It says it can't reach artemis-av.com

Check that this computer is online. Quiver keeps trying by itself (more slowly the longer it can't connect), and **Sync now** tries straight away. Everything on this computer keeps working in the meantime.

### Quiver was signed out

That happens when the computer is signed out from your account page, after a password change, or when the library is deleted. Choose **Sign in…** again.

### Something didn't show up on my other computer

- Are both computers signed in to the same account? Settings shows the email.
- Is sync on, on both, with the same things ticked?
- Choose **Sync now** on the computer that made the change, then on the other.
