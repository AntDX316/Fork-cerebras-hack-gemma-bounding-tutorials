import { readFileSync } from "node:fs";
import { join } from "node:path";

interface RepairExports {
  memory: WebAssembly.Memory;
  __heap_base: WebAssembly.Global;
  closing_suffix(input: number, length: number, scratch: number): number;
}

let instance: RepairExports | undefined;

export function repairJson(input: string): string {
  if (!instance) {
    const bytes = readFileSync(join(process.cwd(), "lib/cerebras/repair/repair.wasm"));
    instance = new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports as unknown as RepairExports;
  }
  const { memory, __heap_base, closing_suffix } = instance;
  const start = Number(__heap_base.value);
  const scratch = start + input.length * 2;
  const required = scratch + (input.length + 1) * 2;
  if (required > memory.buffer.byteLength) {
    memory.grow(Math.ceil((required - memory.buffer.byteLength) / 65536));
  }
  const units = new Uint16Array(memory.buffer, start, input.length);
  for (let i = 0; i < units.length; i++) units[i] = input.charCodeAt(i);
  const count = closing_suffix(start, input.length, scratch);
  const suffix = new Uint16Array(memory.buffer, scratch, count);
  let result = suffix[0] === 34 ? input : input.replace(/,\s*$/, "");
  for (let i = 0; i < count; i += 8192) {
    result += String.fromCharCode(...suffix.subarray(i, i + 8192));
  }
  return result;
}
