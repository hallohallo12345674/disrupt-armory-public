import { hashWatchDogs1 } from "./api";
import type { WatchDogsHashResult } from "./types";

export function calculateWatchDogsHashes(input: string): Promise<WatchDogsHashResult> {
  return hashWatchDogs1(input);
}

export async function calculateXmlBinHex(input: string): Promise<string> {
  const result = await calculateWatchDogsHashes(input);
  return result.xml_bin_hex;
}

export async function calculateFnv32Wd1BigEndian(input: string): Promise<string> {
  const result = await calculateWatchDogsHashes(input);
  return result.fnv32_wd1_big_endian;
}
