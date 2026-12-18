# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Paged historical tick requests can set a request-wide timeout and keep the
  ticks received before it expires on either client.

- `Client::resubscribing_with_interruptions` yields the TWS notice 10182 and its request's
  socket generation. On both clients, a notice already routed when a read starts precedes
  the remaining buffered items, which arrive in their original order before reopening.
