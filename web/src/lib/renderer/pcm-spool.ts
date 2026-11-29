/** Bounded PCM disk spool used only when a compatible browser audio encoder is absent. */
type Access = { write(bytes: Uint8Array, options: { at: number }): number; flush(): void; close(): void };
export class PcmSpool {
  readonly temporaryName = `sono-export-${crypto.randomUUID()}.f32`;
  private root?: FileSystemDirectoryHandle;
  private handle?: FileSystemFileHandle;
  private access?: Access;
  private offset = 0;
  private readonly maxBytes: number;
  constructor(maxBytes = 128 * 1024 * 1024) { this.maxBytes = maxBytes; }
  async start() {
    this.root = await navigator.storage.getDirectory();
    this.handle = await this.root.getFileHandle(this.temporaryName, { create: true });
    this.access = await (this.handle as unknown as { createSyncAccessHandle(): Promise<Access> }).createSyncAccessHandle();
  }
  write(samples: Float32Array<ArrayBuffer>) {
    const bytes = new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength);
    if (this.offset + bytes.length > this.maxBytes) throw new Error(`Compatibility PCM exceeds the configured ${(this.maxBytes / 1048576).toFixed(0)} MiB FFmpeg input limit. Lower bitrate, shorten the range, or choose direct audio encoding.`);
    let at = 0;
    while (at < bytes.length) { const count = this.access!.write(bytes.subarray(at), { at: this.offset }); if (!count) throw new Error('Temporary PCM storage stopped accepting data.'); at += count; this.offset += count; }
  }
  async file(): Promise<File> { this.access!.flush(); this.access!.close(); this.access = undefined; return this.handle!.getFile(); }
  async dispose() { this.access?.close(); this.access = undefined; await this.root?.removeEntry(this.temporaryName).catch(() => {}); }
}
