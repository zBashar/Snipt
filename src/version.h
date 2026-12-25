// To publish an update: raise these numbers, commit, push. GitHub builds it, tests it and publishes the release, and every
// Snipt out there picks it up within a day. Keep both lines the same.
// To try it first: push to the branch "test" instead. Only copies with "Test versions" on get that, as 1.2.3-test.4.
#pragma once
#define SNIPT_VERSION "1.3.1"
#define SNIPT_VERSION_NUMBERS 1,3,1,0

// Where updates come from: owner/name on GitHub.
#define SNIPT_REPO "zBashar/Snipt"

// Where the Donate button in the settings leads.
#define SNIPT_DONATE L"https://github.com/sponsors/zBashar"
