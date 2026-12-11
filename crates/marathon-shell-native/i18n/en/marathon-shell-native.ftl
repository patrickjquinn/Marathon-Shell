## Battery warnings

battery-low-title = Battery Low
battery-low-body = { $level }% remaining
battery-lower-title = Low Battery
battery-lower-body = { $level }% remaining. Connect charger soon.
battery-very-low-title = Very Low Battery
battery-very-low-body = { $level }% remaining. Connect charger immediately.
battery-saver-auto-title = Battery saver on
battery-saver-auto-body = Battery at { $level }%. Saver turns off when you charge.
battery-critical-title = Critical Battery
# $action is what the device does next: PowerOff, Hibernate or HybridSleep.
battery-critical-body = { $action ->
    [Hibernate] Device will hibernate in 10 seconds to prevent data loss
    [HybridSleep] Device will hibernate in 10 seconds to prevent data loss
   *[other] Device will turn off in 10 seconds to prevent data loss
}

## Bluetooth, location and the modem

bluetooth-unknown-device = Unknown Device
bluetooth-app = Bluetooth
bluetooth-open = Open
bluetooth-cancel = Cancel
bluetooth-files = { $count } files
bluetooth-sending = Sending to { $device }
bluetooth-sent = Sent to { $device }
bluetooth-send-failed = Couldn't send to { $device }
bluetooth-unreachable = The device didn't answer
bluetooth-declined = The device didn't take it
bluetooth-accept = Accept file from { $device }?
bluetooth-not-paired = Not paired
bluetooth-accept-action = Accept
bluetooth-decline = Decline
bluetooth-receiving = Receiving from { $device }
bluetooth-received = Received { $name }
# $folder is where it was saved, as Pictures or Downloads.
bluetooth-received-body = From { $device } · in { $folder }
bluetooth-receive-failed = Didn't receive { $name }
location-client-failed = Failed to create location client
location-start-failed = Failed to start location updates
modem-none = No modem available

## Wi-Fi and the hotspot

network-rejected = Connection rejected by NetworkManager (bad config)
network-wrong-password = Incorrect password
network-timeout = Connection timeout
network-not-found = Network not found
# $message is NetworkManager's own reason, in English.
network-failed-because = Failed: { $message }
# $name is NetworkManager's error name.
network-failed-named = Failed ({ $name })
network-couldnt-connect = Couldn't connect
network-no-address = The network gave no address
nfc-app = NFC
nfc-tag-title = NFC tag
nfc-tag-empty = The tag holds nothing to show.
nfc-open = Open
network-portal-app = Wi-Fi
network-portal-title = Sign in to { $ssid }
network-portal-body = This network asks you to sign in before it lets you on the internet.
network-portal-sign-in = Sign in
wifi-enable-failed = Failed to enable WiFi
wifi-disable-failed = Failed to disable WiFi
wifi-disconnect-failed = Failed to disconnect Wi-Fi
wifi-scan-failed = Failed to scan for networks
wifi-unavailable = WiFi not available
hotspot-failed = The Wi-Fi adapter could not start an access point

## Permissions, push, search and sharing

permission-unknown = Unknown permission
push-new = New push notification
# Under an app's name in search results.
search-native-app = Native App
search-marathon-app = Marathon App
share-not-taken = The app did not take the share

## Unlocking

security-pin-empty = PIN cannot be empty
security-password-empty = Password cannot be empty
security-busy = Authentication already in progress
security-bug-report-failed = Couldn't create the bug report
security-bug-report-failed-because = Couldn't create the bug report: { $reason }
security-account-locked = Account locked. Try again in { $seconds ->
    [one] { $seconds } second
   *[other] { $seconds } seconds
}.
security-locked-for = Too many failed attempts. Locked for { $seconds ->
    [one] { $seconds } second
   *[other] { $seconds } seconds
}.
security-try-again-in = Too many failed attempts. Try again in { $seconds ->
    [one] { $seconds } second
   *[other] { $seconds } seconds
}.
security-wrong-pin = Incorrect PIN
security-wrong-password = Incorrect password
security-wrong-pin-left = Incorrect PIN ({ $remaining ->
    [one] { $remaining } attempt remaining
   *[other] { $remaining } attempts remaining
})
security-wrong-password-left = Incorrect password ({ $remaining ->
    [one] { $remaining } attempt remaining
   *[other] { $remaining } attempts remaining
})
security-set-pin-password = System password incorrect. Cannot set Quick PIN.
security-remove-pin-password = System password incorrect. Cannot remove Quick PIN.
security-startup-pin-change-failed = Couldn't change the PIN that unlocks your data at startup
security-startup-pin-off-failed = Couldn't turn off the PIN that unlocks your data at startup
security-biometric-unsupported = Biometric type not supported
security-cannot-erase = This device can't erase itself
# $error is the system's own reason, in English.
security-erase-unreachable = Couldn't reach the erase service: { $error }
security-erase-closed = Couldn't reach the erase service: it closed the connection
remote-connection-on-failed = Couldn't turn on remote connection
remote-connection-off-failed = Couldn't turn off remote connection

## The fingerprint reader

fingerprint-unavailable = Fingerprint not available
fingerprint-not-recognised = Fingerprint not recognized
fingerprint-busy = The fingerprint sensor is busy. Try again in a moment.
fingerprint-start-failed = Fingerprint verification failed to start
fingerprint-retry-scan = Scan quality poor, try again
fingerprint-too-short = Swipe too short, try again
fingerprint-centre = Center your finger and try again
fingerprint-remove = Remove finger and try again
fingerprint-too-many = Too many attempts. Enter your PIN.
fingerprint-pin-after-restart = Enter your PIN. It's needed once after a restart.
fingerprint-needs-pin = Set a quick PIN first: it unlocks the phone when a finger can't
fingerprint-enroll-failed = Couldn't add the fingerprint. Try again.
fingerprint-duplicate = That finger is already added
fingerprint-full = The sensor can't hold more fingerprints
fingerprint-disconnected = The fingerprint sensor stopped responding
fingerprint-delete-failed = Couldn't remove the fingerprint

## Software updates

# The notification's app name.
update-app = Software update
update-open = Open
update-download = Download
update-later = Later
update-restart-now = Restart now
update-tonight = Tonight
update-available-title = Update available
update-available-body = Marathon { $version }
update-restart-title = Restart to finish updating
update-restart-tonight = Marathon { $version } installs tonight while charging.
update-restart-ready = Marathon { $version } is ready.
update-rolled-back-title = Marathon { $version } didn't start
# $previous is the version it went back to.
update-rolled-back-body = The update couldn't start, so Marathon went back to { $previous }.
update-not-installed-title = Marathon { $version } couldn't be installed
# $previous is the version the phone stays on.
update-not-installed-space = There isn't room for its startup files. Marathon stays on { $previous }.
update-not-installed-body = Marathon stays on { $previous } and tries again when it restarts.
update-updated-title = Updated to Marathon { $version }
update-updated-body = Tap to see what's new.
update-installing = Installing update
update-downloading = Downloading update
update-progress = Marathon OS { $version } · { $percent }%

## Weather

weather-timed-out = Timed out
security-combo-pin = Incorrect PIN. The trackpad combination was not changed.
security-combo-store-failed = The trackpad combination could not be saved.
