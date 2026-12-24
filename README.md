Phonon
======
![UI](./data/screenshots/phonon.png)

Simple music player built using GTK4 + Libadwaita.

## Features
Does most of what you expect a basic music player to do. It scans a selected folder and populates the artist list accordingly. The main view shows all of an artist's discography.

#### Notable Features
- Floating marquee that can dock at the bottom (togglable)
- Song waveform progress bar
- Cover art window gradient (togglable)
- Artist searching
- Keyboard controls + key rebinding
- Smooth scrolling lists
- MPRIS support
- Scroll to active artist via currently playing click
- Audio fade in/out for pausing/unpausing

## Installation
For now the only way to install Phonon is to compile from source. You will need a Meson + ninja-build setup along with Rust. You will also need GTK, Libadwaita, and GStreamer dev packages.

#### Fedora Packages
```bash
sudo dnf install gtk4-devel libadwaita-devel blueprint-compiler gstreamer1-devel gstreamer1-plugins-base-devel gstreamer1-plugins-bad-free-devel
```

#### Building & Installing

```bash
meson setup build-release --buildtype=release
```

```bash
meson compile -C build-release
```

```bash
meson install -C build-release
```
I may have missed some packages so please let me know if that was the case.

>[!NOTE]
>The first time opening a music directory will be slow. Phonon takes all cover art and resizes them to cache. Subsequent starts are pretty quick.

## Uninstall
To uninstall just run the following. You must have the build-release still setup.

```bash
sudo ninja -C build-release uninstall
```

#### Releases
I'll try to publish a compiled release in the near future.

## Music Library Structure
Phonon expects albums, EPs, and singles to be in a standalone folder with a cover art image. Discographies do not necessarily have to be in an artist directory, but it's okay if they are. The very first image encountered in that directory will be used for the cover art. 

Phonon currently does NOT read embedded images in music files.

#### Example Structure
```
/Music
|__/Binary System
    |__/Sole Novum
        |__Sole Novum.mp3
        |__cover.png
```

Music with missing metadata will get grouped into an `Unknown` bucket.

## Cached Data
Phonon stores its cache in `~/.cache/phonon`. There is currently no way to clear the cache within Phonon.

For the moment, should you wish to update any cover art, you will have to delete it from the cache manually.
