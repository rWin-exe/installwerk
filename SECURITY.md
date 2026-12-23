# Security

Installers run with a lot of trust, so security reports are handled before everything else.

**Please do not report vulnerabilities in public issues.** Use *Security → Report a vulnerability* on the
repository page. The report is then visible only to the maintainers.

Helpful details are the version, the operating system, the steps to reproduce the problem and what an
attacker could achieve with it.

Until version 1.0 only the latest release receives security fixes.

## What Installwerk takes care of

- The window never has administrator rights. Only a separate process without a window gets them, and only if
  the program is installed for everyone.
- An elevated process trusts nothing that others could have written: the records of installations for everyone
  are in folders that only administrators can change, temporary files are in private folders, and programs for
  everyone cannot be exchanged by everyone, not even on other drives.
- Everything that is loaded is checked before it is started: updates with the key of the author, other software
  with a checksum or the signature of its publisher.
- In a signed installer for Windows, only the package in front of the signature counts. Additions behind it,
  which Windows does not notice, are ignored.
- Passwords that people enter while installing do not get into logs, records or files with answers. Projects
  cannot put them into places that others can read all the time.
- Libraries that somebody places next to an installer are not loaded.

## What it cannot do

- **Protect people from their own programs.** Malware that already runs with the rights of the same person can
  exchange an installer before it is started, or ask for administrator rights itself.
- **Notice missing updates.** Whoever controls the web space, or the connection to it, can hold updates back.
  Older versions or versions of other people are never installed.
- **Hide passwords from administrators**, or, in an installation for everyone, from the people who use the
  program: it has to read them itself.

