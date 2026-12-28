// Two transports to the same Rust dispatcher: Tauri IPC in the desktop
// application, and the loopback development server in a browser.

import { invoke, isTauri } from "@tauri-apps/api/core";

import type { AppState, ExportFormat, ExportOptions } from "./types";

export interface Backend {
  readonly desktop: boolean;
  call<T>(op: string, args?: object): Promise<T>;
  bytes(op: string, args?: object): Promise<Uint8Array>;
  importBytes(name: string, data: Uint8Array): Promise<AppState>;
  /** Each dialog-based action resolves to null when the user cancels it. */
  pickAndImport(): Promise<AppState | null>;
  openProject(): Promise<AppState | null>;
  openRecent(path: string): Promise<AppState>;
  saveProject(saveAs: boolean, suggestedName: string): Promise<AppState | null>;
  exportFile(format: ExportFormat, options: ExportOptions, suggestedName: string): Promise<string | null>;
}

export const IMPORT_EXTENSIONS = ".png,.jpg,.jpeg,.tif,.tiff,.bmp,.pdf";

const tauriBackend: Backend = {
  desktop: true,
  call: (op, args) => invoke("api", { op, args: args ?? {} }),
  bytes: async (op, args) => new Uint8Array(await invoke<ArrayBuffer>("api_bytes", { op, args: args ?? {} })),
  importBytes: (name, data) =>
    invoke("import_file", data, { headers: { "x-file-name": encodeURIComponent(name) } }),
  pickAndImport: () => invoke("pick_import"),
  openProject: () => invoke("open_project"),
  openRecent: (path) => invoke("open_recent", { path }),
  saveProject: (saveAs) => invoke("save_project", { saveAs }),
  exportFile: (format, options) => invoke("export_file", { format, options }),
};

async function request(op: string, args: object | undefined, body?: Uint8Array): Promise<Response> {
  const response = await fetch(`/api/${op}`, {
    method: "POST",
    headers: { "x-floorconvert-args": encodeURIComponent(JSON.stringify(args ?? {})) },
    body: body as BodyInit | undefined,
  });
  if (!response.ok) throw new Error((await response.text()) || `Request failed (${response.status})`);
  return response;
}

function pickFile(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.onchange = () => resolve(input.files?.[0] ?? null);
    input.oncancel = () => resolve(null);
    input.click();
  });
}

function download(name: string, data: Uint8Array) {
  const url = URL.createObjectURL(new Blob([data as BlobPart]));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const httpBackend: Backend = {
  desktop: false,
  call: async (op, args) => (await request(op, args)).json(),
  bytes: async (op, args) => new Uint8Array(await (await request(op, args)).arrayBuffer()),
  importBytes: async (name, data) => (await request("import", { name }, data)).json(),
  async pickAndImport() {
    const file = await pickFile(IMPORT_EXTENSIONS);
    return file ? this.importBytes(file.name, new Uint8Array(await file.arrayBuffer())) : null;
  },
  async openProject() {
    const file = await pickFile(".fcproj");
    if (!file) return null;
    return (await request("open_project", {}, new Uint8Array(await file.arrayBuffer()))).json();
  },
  // A browser has no lasting file paths, so there is no recent list.
  openRecent: async () => {
    throw new Error("Recent projects are available in the desktop application.");
  },
  async saveProject(_saveAs, suggestedName) {
    download(`${suggestedName}.fcproj`, await this.bytes("project_bytes"));
    return this.call("mark_saved");
  },
  async exportFile(format, options, suggestedName) {
    const name = `${suggestedName}.${format}`;
    download(name, await this.bytes("export", { format, options }));
    return name;
  },
};

export const backend: Backend = isTauri() ? tauriBackend : httpBackend;
