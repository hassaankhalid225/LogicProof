// Every test starts with an empty localStorage: settings and unsent drafts (ADR-0049) must not
// leak from one test into the next.
import { afterEach, beforeEach } from "vitest";

beforeEach(() => window.localStorage.clear());
afterEach(() => window.localStorage.clear());
