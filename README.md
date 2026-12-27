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
Download flatpak release and install using flatpak.

If you don't already have the flatpak remote, you will first need to run the following.

```bash
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
```
Afterwards, you should be able to install the flatpak release without issue with the following.

```bash
flatpak install --user phonon-v0.1.0-x86_64.flatpak
```

>[!NOTE]
>The first time opening a music directory will be slow. Phonon takes all cover art and resizes them to cache. Subsequent starts are pretty quick.

## Uninstall
You can uninstall the flatpak with the following command.

```bash
To uninstall just run the following. You must have the build-release still setup.
```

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
