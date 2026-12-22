# Friday for Android

A small app that talks to Friday Core on your Mac or Linux laptop over [Tailscale](https://tailscale.com). It lists the tasks, shows what waits for your approval, lets you approve or reject it, and notifies you of new approvals and failed tasks. No public server, no account.

Kotlin and Jetpack Compose, Android 11 or later. Not tried on a phone yet.

## Set it up

1. On the computer that runs Friday: `fridayd serve --tailnet` (see [SERVER_SETUP.md](../docs/SERVER_SETUP.md)).
2. On the phone: install Tailscale, sign in to the same tailnet, and switch it on.
3. Build the app (below) and install `app/build/outputs/apk/debug/app-debug.apk`.
4. Enter the computer's Tailscale address (`100.x.y.z`, from `tailscale ip -4`; the port is 7341 unless you add another) and the token from its `api-token` file ([where it is](../docs/WEB_DASHBOARD.md)). Copy the token with a password manager, not by chat.
5. Allow notifications.

"Forget token" deletes the token and its key from the phone.

## Build

You need JDK 21 and the Android SDK (platform 36, build tools 35).

```sh
export JAVA_HOME=/opt/homebrew/opt/openjdk@21
export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
cd Android && ./gradlew test lint assembleDebug
```

## Safety

- **Tailscale only.** Core speaks plain HTTP, which is fine only inside the encrypted tailnet. Android cannot limit cleartext to an address range, so the app does: it accepts only numeric addresses in 100.64.0.0/10, and sends nothing unless the connection goes through a VPN with such an address.
- **The token** is encrypted with a key in the Android Keystore, left out of backups and phone transfers, and never logged.
- **Approving** always asks once more and shows the full action, with hidden characters made visible. Just before it answers, the app checks that the task still waits for the same thing.
- **Notifications** never say what the action is, on the lock screen or anywhere else. If the phone hides sensitive notifications when locked, the task number is hidden too. There is no approve button in them.

## How it works

- `link/`: the API client, address check, JSON and "what is new", in plain Kotlin and tested against a local fake server.
- `data/`: the saved connection, the Tailscale check, notifications and the background check.
- `ui/`: the screens.

The list refreshes every 4 seconds while the app is open. In the background WorkManager checks about every 15 minutes, the shortest Android allows, and later when the phone is saving battery. For faster alerts use [ntfy](../docs/NTFY_SETUP.md).

Later: push instead of polling, adding tasks, live logs, and voice.
