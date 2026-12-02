// Contracts' own interface (Ferrum docs/plan/apps-ui.md): contracts, clauses, renewals and obligations, built with
// Ferrum-Frontend's packages and libraries from the sibling checkout: ../../ferrum/web, where CI
// checks it out too.
import { ferrumApp } from "../../ferrum/web/packages/build/vite.mjs";

const config = ferrumApp(import.meta.url);
// The tests' one setup file: a data router starts under Node 24 (src/test-setup.ts).
export default { ...config, test: { ...config.test, setupFiles: ["src/test-setup.ts"] } };
