// fflate encodes ZIP timestamps with local Date getters. Fixed calendar
// components keep the DOS timestamp identical across UTC and non-UTC hosts.
export const REPRODUCIBLE_ZIP_MTIME = new Date(2026, 0, 1, 0, 0, 0);
