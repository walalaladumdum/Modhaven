// Typen der Oberfläche.
export type Pack = {
  source: string; id: string; slug: string; title: string; description: string;
  icon: string; url: string; downloads: number; version: string; loader: string; score: number;
};

export type InstalledMod = { kind?: string; source: string; id: string; title: string; fileName: string; url: string; versionId?:string; versionLabel?:string; icon?:string; iconChecked?:boolean; enabled?:boolean };

export type Instance = { mangohud?:boolean; gamemode?:boolean; id: string; name: string; version: string; loader: string; loaderVersion?: string; projectId?:string; packSource?:string; packVersionId?:string; packVersionLabel?:string; javaPath?:string;javaArgs?:string;syncOptions?:boolean; minMemoryMb?:number; maxMemoryMb?:number; autoMemory?:boolean; authorMemoryMb?:number|null; source: string; path: string; mods: InstalledMod[]; icon?:string; preCommand?:string; postCommand?:string; wrapperCommand?:string; environmentVariables?:Record<string,string>;displayMode?:string;windowWidth?:number;windowHeight?:number;playTimeSeconds?:number };

export type LaunchSettings = {javaArgs?:string;preCommand:string;postCommand:string;wrapperCommand:string;environmentVariables:Record<string,string>;hideWindowWhenGameRuns?:boolean;mangohud?:boolean;gamemode?:boolean};

export type JavaInstallation = {path:string;version:string;major:number};

export type SystemMemory = {totalMb:number;recommendedMb:number;safeMaxMb:number};

export type StorageCandidate = {path:string;instanceCount:number};

export type PackUpdate = {instanceId:string;currentLabel:string;latestLabel:string;gameVersion:string;loader:string};

export type PackUpdateState = {status:"loading"|"current"|"available"|"error"|"untracked";update?:PackUpdate;error?:string};

export type AuthProfile = { id:string; name:string };

export type AuthStatus = { clientId:string; profile:AuthProfile|null; connected:boolean };

export type MinecraftSkin = {id:string;state:string;url:string;variant:string};

export type MinecraftCape = {id:string;state:string;url:string;alias:string};

export type MinecraftCosmetics = {skins:MinecraftSkin[];capes:MinecraftCape[]};

export type SkinLibraryItem = {id:string;name:string;variant:string;dataUrl:string};

export type Page = "Entdecken" | "Meine Instanzen" | "Favoriten" | "Vergleich" | "Log" | "Einstellungen";

export type InstanceView = "tiles" | "list" | "table";

export type LaunchState={state:string;message:string;percent:number|null};

export type PackProgress={stage:string;message:string;current:number;total:number};

export type BlockedMod={projectId:string;fileId:string;name:string;fileName:string;url:string;present:boolean;otherVersion:boolean};

export type SkinViewer={setSkin:(url:string,slim:boolean)=>void;setSlim:(slim:boolean)=>void;setCape:(url:string)=>void};

export type ImportCandidate={path:string;name:string;launcher:string;version:string;loader:string;loaderVersion:string;modCount:number;guessed:boolean};

export type PackStats={modCount:number;modsBytes:number;overridesBytes:number};

export type ModCompat = { gameVersion: string; loaders: string[] };
