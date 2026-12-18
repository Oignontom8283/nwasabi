# Security policy

## Reporting a vulnerability

Privately, not in a public issue: contact the repository maintainer.

- **Preferably** on Discord or another platform where he is officially present, if you have the means to. No link is
  given here, and he does not accept friend requests from people with whom he shares no server or contact.
- **Otherwise by email**: the address is his GitHub username in lowercase followed by `@gmail.com`. Expect a reply that
  will probably not be quick.

Only the latest release receives fixes.

## What is not a vulnerability

- A JSON file that points to another file with `link:`: it is read with the rights of the person running Nwasabi, like
  any program given a path.
- Deliberately exposing the server or the GDB port to a network (`--host`): anyone on that network can then use it.
- An app that crashes or stops on an error: that is a bug, to report in an issue.

## The NumWorks calculator

A vulnerability in the calculator, its system or NumWorks' services does not concern this project: report it directly
to NumWorks.
