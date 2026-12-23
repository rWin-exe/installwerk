# Design decisions

Short records of choices that shape the project: what was decided, why, and what it costs. New
entries are added at the end; a decision that no longer holds is replaced by a new entry.

## 1. Rust for everything

One language for the runtime, the builder, the command line and the visual editor. It produces small
programs that need nothing on the target computer, builds for all three systems, and rules out whole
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
would have to be written three times.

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
