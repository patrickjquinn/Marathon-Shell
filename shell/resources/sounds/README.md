# Marathon sounds

Every sound here is original to Marathon OS. `scripts/sounds/marathon-sounds.py`
synthesises them from code (numpy only, no samples or recordings) and encodes
them as 48 kHz stereo Ogg Vorbis. They are licensed like the rest of this
repository, under the Apache License 2.0.

- `ringtones/`: loop seamlessly, 15 to 30 s. The default is Ridgeline.
- `notifications/`: under 1.5 s. The default is Crest.
- `alarms/`: start gentle and build, then repeat from their `LOOPSTART` to
  their `LOOPEND` tag (in samples), so they stay at full intensity after the
  first pass. The
  default is First Light; Reveille is the loud one, for heavy sleepers.
- `timers/`: short loops. The default is Hourglass.

Do not edit the files by hand. Change the script and run it again:

    python3 scripts/sounds/marathon-sounds.py
    python3 scripts/sounds/check-sounds.py --preview /tmp/marathon-sounds

The check measures true peak, loudness (BS.1770), length, clicks and loop
seams; `--preview` writes an audition page with a spectrogram of each sound.
