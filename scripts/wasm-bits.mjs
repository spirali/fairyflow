// Loads the wasm32 build of the expression bit cases and compares every result with the bits
// that the native test wrote to target/bit_cases.json. Exits non-zero on any difference.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const wasmPath = join(root, "target/wasm32-unknown-unknown/release/wasm_bits.wasm");
const casesPath = join(root, "target/bit_cases.json");

const cases = JSON.parse(readFileSync(casesPath, "utf8"));
const { instance } = await WebAssembly.instantiate(readFileSync(wasmPath), {});
const { case_count, case_bits } = instance.exports;

let failures = 0;
if (case_count() !== cases.length) {
  console.error(`wasm has ${case_count()} cases, native wrote ${cases.length}`);
  failures += 1;
}
cases.forEach(({ expr, bits }, i) => {
  const got = BigInt.asUintN(64, case_bits(i)).toString(16).padStart(16, "0");
  if (got !== bits) {
    console.error(`${expr}: wasm ${got}, native ${bits}`);
    failures += 1;
  }
});
if (failures > 0) process.exit(1);
console.log(`wasm-bits: ${cases.length} cases are bit-identical`);
