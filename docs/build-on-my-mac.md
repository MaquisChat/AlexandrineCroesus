# Building Croesus on your own Mac

A downloaded copy of Croesus will not open on your Mac, because it is not
signed with a paid Apple certificate. So you build it on the Mac itself:
macOS opens an app built on the Mac without that check. You chose this on
2026-12-17 (note 0009).

The first time takes about an hour, most of it waiting for downloads. After
that, each new version is one command and about fifteen minutes.

## Why a separate account

Building Croesus downloads about 650 open-source packages and runs their
build code. You build in a separate, ordinary (not administrator) account,
so that none of that code can read your own files, where your vault will
live. The finished app is then copied into your Applications folder and
runs in your own account as usual. Nothing in the build account ever sees
your money data.

You need about 10 GB of free disk space.

## Once: set up the build account

1. **Make the account.** Apple menu > System Settings > Users & Groups >
   Add User (or Add Account). Choose "Standard". Full name: `Croesus Build`.
   Give it a password you will remember. Click Create User.
2. **Switch to it.** Apple menu > Log Out, then log in as Croesus Build.
   Skip the questions macOS asks a new account (Apple Account, Siri and so
   on); none is needed.
3. **Open Terminal.** Press Command-Space, type `Terminal`, press Return.
   In the steps below, copy each command exactly, paste it into Terminal
   and press Return. Wait until the last line ends in `%` again before the
   next one.
4. **Install Apple's command-line developer tools.** Paste:

   ```
   xcode-select --install
   ```

   A window appears. Click Install, then Agree. macOS asks for an
   administrator's name and password: type your own (your usual account's
   name and Mac password). This takes 5 to 30 minutes. Wait until the
   window says the software was installed, then click Done.
5. **Install Rust.** Paste:

   ```
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

   When it asks how to proceed, press Return for the standard
   installation. When it ends with "Rust is installed now", quit Terminal
   (Command-Q) and open it again (step 3).
6. **Install Node 22.** In Safari, open
   `https://nodejs.org/dist/latest-v22.x/` and click the file whose name
   ends in `.pkg` (for example `node-v22.24.0.pkg`). Open it from
   Downloads, click Continue through the installer, and type your own
   administrator name and password when asked.
7. **Get Croesus.** Paste:

   ```
   git clone https://github.com/MaquisChat/AlexandrineCroesus.git ~/Croesus
   ```

8. **Build it.** Paste these two lines (one, Return, then the other,
   Return):

   ```
   cd ~/Croesus
   bash scripts/setup-mac.sh && just mac-app
   ```

   The first build takes 10 to 30 minutes. Many lines scroll past; that is
   normal. It is finished when the last line reads:
   `mac-app: Croesus is ready in /Users/Shared/Croesus.app`.
   If it stops with a line starting `error` or `setup-mac:` instead, copy
   only that last line (it holds no personal information) and send it to
   the builder.
9. **Go back to your own account.** Apple menu > Log Out, then log in as
   yourself.

## Each time: put the app in Applications

1. In Finder, choose Go > Go to Folder…, type `/Users/Shared` and press
   Return.
2. Click **Croesus** once, then choose Edit > Copy.
3. Choose Go > Applications, then Edit > Paste. If Finder says an item
   named Croesus already exists, choose Replace.
4. Open Croesus from Applications. It opens without any warning, because
   it was built on this Mac.

What you should see today: one window titled "Croesus" showing "Croesus"
and, under it, "Empty shell." It holds no data and connects to nothing.
Quit it with Croesus > Quit Croesus.

Please tell the builder: did the window open (yes or no)? If macOS showed
any message, copy its words.

## Each new version

1. Log in as Croesus Build and open Terminal.
2. Paste:

   ```
   cd ~/Croesus && git pull && just mac-app
   ```

3. Log back in as yourself and copy the app into Applications as above.

## If something goes wrong

- "command not found: just" or "command not found: cargo": quit Terminal
  and open it again, then run the command again.
- "xcode-select: note: Command line tools are already installed": step 4
  was already done; go on with step 5.
- Never paste anything from your own account, your bank or your vault into
  Terminal or into a message to the builder.
