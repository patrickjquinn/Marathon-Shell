# Marathon App Publishing Guide

This guide walks you through publishing your app in Reef, Marathon's store.

## Prerequisites

- Completed app following Marathon guidelines
- A minisign key for code signing
- App tested on real device

## Step 1: Prepare Your App

### 1.1 Final Testing

```bash
# Test installation of the unpackaged app (directories are unsigned)
MARATHON_ALLOW_UNSIGNED=1 marathon-dev install ./my-app

# Test on actual device
# Verify all features work correctly
```

### 1.2 Optimize Assets

- **Icons**: Provide SVG icon (512x512 design size)
- **Images**: Optimize and compress all images
- **Code**: Remove debug logging and test code

### 1.3 Update Manifest

Ensure your `manifest.json` is complete:

```json
{
  "id": "com.yourcompany.appname",
  "name": "Your App Name",
  "version": "1.0.0",
  "entryPoint": "YourApp.qml",
  "icon": "assets/icon.svg",
  "author": "Your Name or Company",
  "description": "Brief description of your app",
  "permissions": ["network"],
  "minShellVersion": "1.0.0",
  "categories": ["Productivity"],
  "searchKeywords": ["keyword1", "keyword2"]
}
```

## Step 2: Code Signing

### 2.1 Make a minisign key (first time only)

```bash
minisign -G     # ~/.minisign/minisign.key and ~/.minisign/minisign.pub
```

You'll submit `minisign.pub` with your first app. See
[CODE_SIGNING_GUIDE.md](CODE_SIGNING_GUIDE.md).

## Step 3: Package and Sign Your App

```bash
# Creates my-app.marathon and my-app.marathon.minisig
marathon-dev package ./my-app my-app.marathon --key ~/.minisign/minisign.key

# Check the signature against your device's trusted keys
marathon-dev verify my-app.marathon
```

## Step 4: List your app in Reef

There is no developer portal or developer account yet. Reef, Marathon's
store, lists apps from a signed catalogue in
[patrickjquinn/marathon-updates](https://github.com/patrickjquinn/marathon-updates),
described in [reef/marathon-catalogue.md](reef/marathon-catalogue.md).

1. Host your signed `.marathon` package and its `.minisig` somewhere stable
   (a GitHub release of your own repository works).
2. Open an issue or pull request on marathon-updates with:
   - your catalogue entry (`name`, `title`, `summary`, `description`,
     `category`, `icon`, `screenshots`, `homepage`, `spdx`, `licence`,
     `install`), following the catalogue document;
   - your `minisign.pub`, for your first app;
   - the devices you tested on.
3. The maintainer checks the package, adds the entry, signs the catalogue
   and publishes it. Phones pick it up the next time Reef refreshes.

Apps already on Flathub or F-Droid appear in Reef without a submission; a
catalogue entry only adds Marathon-specific details, such as screenshots or
a price.

## Step 5: Updates

1. Increase `version` in `manifest.json` (semantic versioning:
   `MAJOR.MINOR.PATCH`).
2. Test on a device, then package and sign again:

   ```bash
   marathon-dev package . my-app.marathon --key ~/.minisign/minisign.key
   ```

3. Publish the new package and open an issue or pull request on
   marathon-updates with the new version and its `install` details.

## Paid apps

A catalogue entry can carry a one-off or subscription licence with your own
`purchase_url` (see `licence` in the catalogue document). Marathon does not
process payments or take a share; your app checks its own licence.

## Guidelines

- Request only the permissions you use, and say why in the description.
- Use real screenshots of the app on a Marathon phone.
- Follow the Marathon UI guidelines; support portrait, and landscape where it
  makes sense.
- No hidden functionality, undisclosed data collection, or trademark misuse.

## Troubleshooting

### Package validation fails

- Check `manifest.json` syntax and required fields.
- Make sure the icon file exists.
- Check QML with `qmllint`.

### Signature verification fails

- Ship `my-app.marathon.minisig` with the package.
- Sign again after any change to the package.
- Sign with the key whose `minisign.pub` you submitted.

## Help

- Questions and bugs: [Marathon-Shell issues](https://github.com/patrickjquinn/Marathon-Shell/issues)
- Store listings: [marathon-updates issues](https://github.com/patrickjquinn/marathon-updates/issues)
