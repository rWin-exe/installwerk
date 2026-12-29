# Design decisions

Short records of choices that shape the project: what was decided, why, and what it costs. New
entries are added at the end; a decision that no longer holds is replaced by a new entry.

## 1. Rust for everything

One language for the runtime, the builder, the command line and the visual editor. It produces small
programs that need nothing on the target computer, builds for all four systems, and rules out whole
classes of memory errors, which matters for a program that often runs with administrator rights.

## 2. One prebuilt runtime, the project is data

An installer is the runtime for its target system plus a compressed package. Building therefore needs
neither a compiler nor the target system: the builder copies the runtime, attaches the package and
adjusts icon and version details. The project never becomes code, so a mistake in it cannot do more
than the documented features allow.

## 3. The window is drawn in software

Installers run where nothing has been set up yet: fresh machines, virtual machines, remote sessions,
sandboxes. Graphics acceleration is often missing exactly there. A setup window is small and mostly
still, so the processor draws it easily (about 6 ms for a full frame in our measurements). This
removes a whole class of start-up failures and keeps the program small.

The widgets come from `egui`, which brings keyboard handling, text input and screen reader support.
Web views were ruled out because they are not present everywhere; system toolkits because the wizard
would have to be written once for every system.

## 4. A single compression method

Files are packed with LZMA2 in independent blocks, as ordinary `.xz` data. On a mixed sample of
programs, libraries and scripts it was about 7 % smaller than the best setting of the faster
alternative we measured. The slower unpacking is compensated by using all processor cores. One method
means one code path to test and secure, and no C compiler is needed to build Installwerk.

## 5. No scripting language

Scripts are the main reason installer projects become hard to read. The common reasons to need one
(conditions, required software, input pages, settings files, commands) are covered by declarative
entries. Anything special goes into a program that the installer runs, with an optional counterpart for
uninstalling.

## 6. Uninstalling follows a record, not a script

During installation every created item is recorded. Uninstalling and rolling back walk through this
record backwards. The author never writes uninstall steps, so none can be forgotten, and a folder is
only removed when nothing else is left in it.

## 7. Readable, permanent IDs

A project is identified by a readable ID such as `com.example.notes`. It is written into the project
file once and never changes. There are no generated numbers that differ between branches or have to be
renewed for a new version.

## 8. Every part of a setup is in one file format version

Runtime and package are always built together, so the package format may change between releases. What
must stay readable is the installation record on users' computers, because a newer installer has to
upgrade what an older one installed.

## 9. The system downloads, the signature decides

Required software is loaded with what every system already has: the HTTP functions of Windows, `curl` or
`wget` elsewhere. That saves each installer an encryption library of about a megabyte, and proxy settings
and certificates of the computer apply automatically. Only encrypted addresses are allowed.

A loaded file is never started unchecked. Projects state its checksum. For the few common packages that
Installwerk knows, the publisher offers the latest version under a fixed address, so a checksum would be
outdated soon; there, the installer accepts only a valid signature of that publisher.

## 10. Configuration files are filled in, not edited

Answers get into configuration files through placeholders in a file of the project. That works for every
text format, and the result is known beforehand. Changing single values in files that already exist was
left out on purpose: such files belong to somebody else, and nobody could say what uninstalling should do
with them.

## 11. Updates are plain files with a signature

There is no service behind updates, only a small file next to the installers on any web space. It is signed
with a key that belongs to the author, so the web server does not have to be trusted. The uninstaller does the
work: it is on every computer anyway, and it can replace the program without being in its way. Updates always
load the complete installer. Loading only the differences would save time for a few large programs, but every
installer would have to know how to get from each old version to the new one.

## 12. Signing belongs to other programs

Certificates are in files, on USB sticks and in the cloud, and the rules for them change every year. Installwerk
therefore calls the program that knows them instead of imitating it. What only Installwerk can do is to make
sure that the signatures survive: the uninstaller for Windows is signed before it is packed, and its signature
is put back into place while installing.

## 13. FreeBSD is a system of its own, not another Linux

Desktops, icons and menus are the same on both, and so is the code for them. Everything else differs: programs for one
do not run on the other, other software belongs into `/usr/local`, and services are described in another way. If a
project for Linux were simply used for FreeBSD as well, all of that would only be noticed on the computers of others. So
a project names FreeBSD, and nothing that is meant for Linux is taken for it. In return, it gets everything the other
systems have, including the wizard.

There are no computers with FreeBSD among those that test Installwerk. Its tests run in a virtual machine there, with
the image that the FreeBSD project itself offers for this purpose.

## 14. Packages are written without the tools of the distributions

Each package manager has a format of its own, but all of them consist of known parts: an archive, checksums, and a
description. Writing them directly means that every package can be built on every system, and that the same project
always gives the same file. The price is that nobody warns us if a format changes. That is why the real package managers
install, check and remove a package of every kind whenever Installwerk changes.

Packages for Arch Linux are compressed with zstd, which nothing else here needs. It is used for this form alone, and
only for writing; decision 4 still holds for installers.

## 15. Alpine Linux gets packages, but no installer

Alpine Linux has another C library than all other distributions, so neither their programs nor our installer run there.
A second installer for it would double the work for a system that is rarely used with a desktop. Packages are
different: Alpine Linux is common in containers and for automatic builds, and a package is just right there. So `apk`
is a form like the others, and the project provides programs that run there. Installwerk points it out if they do not.

## 16. Everybody can read and operate the wizard, whatever the project looks like

An installer is often the first thing that people see of a program, and nobody can choose another one. So it has to work
for those who see little or nothing, or who use no mouse. Writing has a contrast of at least 4.5:1, the edges of
controls 3:1, and tests calculate that for all colours. If the accent colour of a project is not enough, it becomes a
little darker or lighter. The price is that a button does not always have exactly the colour of the company.

What others see next to a control also belongs to its description for screen readers, and they say by themselves what
changes. Tests operate wizard and Studio through this information alone.

## 17. Scripts of others are read, but not run

Scripts for Inno Setup and NSIS contain code, and code can do anything. Running it to see what happens would mean to
imitate both programs, and the result would only be right for a single computer. So the import reads what is written
there, follows the conditions that have the same answer on every computer, and takes over what has a counterpart. For
everything else it says in which line it is and which setting usually does the same.

The price is that somebody has to look at the result. But a project that seems to be complete and is not would only be
noticed by the people who install it.

## 18. MSI packages describe the project instead of hiding the installer

The easy way to an MSI package is to put the installer inside and to run it. Well-known programs do that. But then
Windows does not know what belongs to the program. It cannot repair it or undo half an installation, administrators
cannot see or choose anything, and the program is in the list twice. So the project is translated into the tables of
Windows, just as it is into the formats of Linux distributions, and nothing of Installwerk is inside.

The price is that everything Installwerk can do exists a second time in the way of Windows, and that a few things are
not possible: questions, files that are filled in while installing, and software of others. The container, the archive
and the database are written here, because the tools of Microsoft only run on Windows. That is why other libraries,
Wine and Windows itself read and install such packages whenever Installwerk changes.
