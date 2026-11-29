declare module 'qrcode' {
  // Browser API used by SonolusLevelCard.
  export default class QRCode {
    static toDataURL(text: string, options?: { width?: number; margin?: number }): Promise<string>;
  }
}
