// Calls to the local server. The types mirror what the Rust code sends.

export interface Status {
  /** Null until the user has chosen a folder. */
  library: Library | null
  scan: { progress: Progress | null; last: ScanEnd | null }
  faces: FaceAnalysis
}

export interface Library {
  root: string
  photos: FileCounts
  videos: FileCounts
  missing: number
  problems: number
  positions: Positions
}

/** Files of one kind present on the disk. */
export interface FileCounts {
  /** Read, and usable by the application. */
  ready: number
  /** Waiting to be read by the scan. */
  unread: number
  /** Read, but damaged or in a format that is not supported. */
  failed: number
}

/** Room taken on the disk, in bytes. */
export interface Storage {
  /** Every file present, copies included. */
  photos: number
  videos: number
  /** For all the folders ever opened. */
  application: { thumbnails: number; index: number; faces: number; models: number }
  /** Where the application keeps the index. */
  folder: string
}

/** Numbers of photos. */
export interface Positions {
  located: number
  /** With a position too, but the application cannot display them. */
  located_hidden: number
  /** Not looked at yet, or unreadable: those are listed as problems. */
  unchecked: number
}

export type Progress =
  | { phase: 'inventory'; found: number }
  | { phase: 'positions'; finished: number; total: number }
  | { phase: 'reading'; finished: number; total: number }
  | { phase: 'details'; finished: number; total: number }
  | {
      phase: 'videos'
      finished: number
      total: number
      bytes_read: number
      bytes_total: number
    }

/** What a scan brought, for one kind of files. */
export interface Changes {
  added: number
  modified: number
  moved: number
}

export type ScanEnd =
  | {
      outcome: 'completed'
      photos: Changes
      videos: Changes
      /** Videos without a date or a thumbnail, because FFmpeg is not installed. */
      without_ffmpeg: number
    }
  | { outcome: 'interrupted' }
  | { outcome: 'failed'; message: string }

/** Files shown together. */
export interface Group {
  key: string
  /** Photos and videos. */
  count: number
  /** Videos among them. */
  videos: number
}

/** A week, named by its Monday. */
export interface Week extends Group {
  /** Width of each file for a height of 100, in the order of the photos of the
      week; 0 for a video, whose shape is not known. */
  shapes: number[]
}

/** A folder that directly contains photos or videos, named by its path. */
export interface FolderGroup extends Group {
  /** Files found on the disk, but not read yet by the scan. `videos` includes
      those that are videos. */
  unread: number
  /** Hash of the latest file that has a thumbnail. */
  cover: string | null
}

/** A photo or a video. */
export interface Photo {
  id: number
  path: string
  is_video: boolean
  hash: string
  /** `YYYY-MM-DDTHH:MM:SS`, local time where the photo was taken. */
  taken_at: string
  date_is_estimated: boolean
  /** Null for a video. */
  width: number | null
  height: number | null
  incomplete: boolean
  /** Null for a photo, and for a video that FFmpeg could not read. */
  duration_ms: number | null
  has_thumbnail: boolean
  /** Only among the photos of one person: where they are. */
  frames?: Area[]
}

/** Part of an upright photo, in shares of its sides. */
export interface Area {
  left: number
  top: number
  width: number
  height: number
}

/** Faces that look like the same person. One alone is a group too. */
export interface FaceGroup {
  number: number
  name: string | null
  /** 0 for someone with a name who is only in other folders. */
  photos: number
  portrait: Portrait | null
}

/** A face to show. */
export interface Portrait {
  /** Hash. */
  photo: string
  frame: Area
}

/** Someone on a photo. */
export interface Person {
  /** Number of their group. */
  number: number
  name: string | null
  /** Several with a mirror or in a collage. */
  frames: Area[]
}

/** What the user said of the groups. */
export interface Correction {
  id: number
  action: 'name' | 'join' | 'remove' | 'give'
  /** Names of the group before and after; null if it had none. */
  before: string | null
  after: string | null
  /** How many have changed group. */
  faces: number
  /** `YYYY-MM-DDTHH:MM:SSZ`, UTC. Null if it was made before the dates were kept. */
  made_at: string | null
  /** Null as long as it stands. */
  undone_at: string | null
}

export interface FaceStatus {
  analysis: FaceAnalysis
  /** Names of the models: one finds the faces, the other tells people apart. */
  models: { finding: string; recognising: string }
  counts: {
    /** Photos, here and below. */
    analysed: number
    remaining: number
    faces: number
    groups: number
    alone: number
    /** Faces not compared with the others yet. */
    waiting: number
  }
}

export type FaceAnalysis =
  | { state: 'idle' }
  /** `total` is 0 while the models are being loaded. */
  | {
      state: 'running'
      finished: number
      total: number
      faces: number
      /** One of the faces just found. */
      latest: Portrait | null
    }
  | { state: 'grouping' }
  | {
      state: 'done'
      report: { analysed: number; faces: number; skipped: Problem[]; stopped: boolean }
    }
  | { state: 'missing_model'; file: string; folder: string }
  | { state: 'failed'; message: string }

/** A photo that has a position, in decimal degrees. */
export interface MapPhoto {
  id: number
  hash: string
  latitude: number
  longitude: number
}

/** In decimal degrees. */
export interface Place {
  latitude: number
  longitude: number
}

/** What the viewer shows besides the photo. */
export interface FileDetails {
  /** Every file with this content, itself included. */
  copies: PhotoCopy[]
  place: Place | null
}

export interface Problem {
  path: string
  reason: string
}

/** Files that are strictly identical. Sizes are in bytes. */
export interface DuplicateGroup {
  hash: string
  is_video: boolean
  copies: number
  /** Of one copy. */
  size: number
  /** Space regained by keeping a single copy. */
  reclaimable: number
}

export interface Duplicates {
  /** Those that take the most space first. */
  groups: DuplicateGroup[]
  /** Files known but not read yet, which may be copies too. */
  unread: number
}

export interface PhotoCopy {
  path: string
  size: number
  /** Date of the file: `YYYY-MM-DDTHH:MM:SS`, local time. */
  modified_at: string
}

/** Paths are relative to the library, here and below. */
export interface LibraryFolders {
  path: string
  folders: { name: string; path: string }[]
}

/** What a move would do. Nothing has changed yet. */
export interface MoveCheck {
  /** Real name of the folder. */
  folder: string
  is_new: boolean
  photos: PhotoCheck[]
}

export interface PhotoCheck {
  id: number
  /** Null if the photo is no longer in the library. */
  path: string | null
  /** Why the photo would stay where it is; null if it can move. */
  problem: string | null
  /** To offer when the photo's own name is taken. */
  free_name: string | null
  /** Files that go with the photo, and would be left behind. */
  companions: string[]
}

export interface PhotoToMove {
  id: number
  /** Only if the user accepted another name. */
  name?: string
}

export interface MoveResult {
  folder: string
  /** In the history; null if no photo could be tried. */
  operation: number | null
  moved: number[]
  refused: { id: number; path: string | null; reason: string }[]
}

/** One move, or its undo. Folders are null when there are several. */
export interface Operation {
  id: number
  /** `YYYY-MM-DDTHH:MM:SSZ`, UTC. */
  started_at: string
  /** The operation this one goes back on. */
  undoes: number | null
  source: string | null
  destination: string | null
  moved: number
  /** Among those that moved. */
  undone: number
  refused: number
  uncertain: number
}

export interface HistoryEntry {
  source: string
  destination: string
  state: 'planned' | 'moved' | 'refused' | 'uncertain'
  reason: string | null
  undone: boolean
}

/** One import. It cannot be undone. */
export interface PastImport {
  id: number
  /** `YYYY-MM-DDTHH:MM:SSZ`, UTC. */
  started_at: string
  /** Where the files went, relative to the library. */
  folder: string
  copied: number
  refused: number
  /** An interruption that could not be checked yet. */
  uncertain: number
}

export interface ImportedFile {
  /** Whole path, at the time of the import. */
  source: string
  destination: string
  state: 'planned' | 'copied' | 'refused'
  reason: string | null
}

/** Each kind is numbered apart. */
export type HistoryEvent =
  | ({ kind: 'move' } & Operation)
  | ({ kind: 'import' } & PastImport)
  | ({ kind: 'correction' } & Correction)

/** The last one of each kind already known, if any. */
export interface HistoryCursor {
  move?: number | undefined
  import?: number | undefined
  correction?: number | undefined
}

export interface UndoResult {
  moved: number[]
  /** `path`: where the photo stays. */
  refused: { path: string; reason: string }[]
}

export interface DiskFolders {
  /** Null for the list of disks. */
  path: string | null
  parent: string | null
  folders: { name: string; path: string }[]
}

/** Numbers of files, for one kind. */
export interface ImportTally {
  new: number
  /** Their content is already in the library. */
  present: number
  /** Identical to a new one, elsewhere in the sources. */
  repeated: number
}

export interface NewInFolder {
  folder: string
  photos: number
  videos: number
}

/** A phone plugged into the computer that runs the application. */
export interface PluggedPhone {
  id: string
  name: string
}

/** What it says of itself. While it is locked, it says nothing. */
export type PhoneCard =
  | { state: 'ready'; name: string; bytes_used: number; bytes_total: number }
  | { state: 'waiting'; reason: string }

export interface ImportSummary {
  photos: ImportTally
  videos: ImportTally
  bytes_to_copy: number
  /** Neither photos nor videos, most numerous first. */
  ignored: IgnoredFiles[]
  /** Left on the phone on purpose: folders of thumbnails, and files of its trash. */
  thumbnail_folders: number
  trashed: number
  /** Where the new files are, the fullest folder first. */
  folders: NewInFolder[]
  /** Whole paths, here and below. */
  problems: Problem[]
}

export interface IgnoredFiles {
  /** Without the dot; empty for files that have none. */
  extension: string
  count: number
}

export interface ImportReport {
  /** Relative to the library. */
  folder: string
  photos: number
  videos: number
  refused: Problem[]
  /** Files not tried, because the import stopped before. */
  remaining: number
  /** Why it stopped before the end. */
  stopped: string | null
}

/** The file being read, by its path in its source. */
export interface CurrentFile {
  path: string
  bytes_done: number
  bytes_total: number
}

export type ImportProgress =
  | { step: 'connecting' }
  | { step: 'library'; found: number }
  | {
      step: 'listing'
      found: number
      /** Counted on a phone only, and how many there were the last time. */
      folders: number
      folders_expected: number | null
    }
  | {
      step: 'comparing'
      finished: number
      total: number
      bytes_read: number
      bytes_total: number
      file: CurrentFile
    }

export interface CopyProgress {
  /** Where the files arrive, from the root of the library; null at the start. */
  folder: string | null
  finished: number
  total: number
  bytes_done: number
  bytes_total: number
  file: CurrentFile | null
  /** The copy of this file is being compared with its original. */
  checking: boolean
}

export type ImportStatus =
  | { state: 'idle' }
  | { state: 'analysing'; progress: ImportProgress }
  | { state: 'ready'; sources: string[]; summary: ImportSummary }
  | { state: 'copying'; progress: CopyProgress }
  | {
      state: 'done'
      report: ImportReport
      /** What the analysis had left out, on the source only. */
      ignored: IgnoredFiles[]
      problems: Problem[]
    }
  | { state: 'failed'; message: string }

/** Nothing answers: the application is not running. */
export class NoAnswer extends Error {
  constructor() {
    super("L'application ne répond pas. Est-elle toujours lancée ?")
  }
}

/** Sends a request; on failure, throws an error whose message can be shown. */
async function send(
  method: string,
  path: string,
  body?: unknown,
  headers: Record<string, string> = {},
): Promise<Response> {
  let response: Response
  try {
    response = await fetch(`/api${path}`, {
      method,
      headers,
      ...(body !== undefined && {
        headers: { ...headers, 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      }),
    })
  } catch {
    throw new NoAnswer()
  }
  if (!response.ok) {
    const answer: { error?: string } = await response.json().catch(() => ({}))
    throw new Error(answer.error ?? `Erreur inattendue (${response.status}).`)
  }
  return response
}

async function get<T>(path: string): Promise<T> {
  return (await send('GET', path)).json()
}

async function post<T>(path: string, body?: unknown): Promise<T> {
  return (await send('POST', path, body)).json()
}

export const getStatus = () => get<Status>('/status')
export const getWeeks = () => get<Week[]>('/weeks')
export const getPhotosOfWeek = (monday: string) =>
  get<Photo[]>(`/photos?week=${encodeURIComponent(monday)}`)
export const getFolders = () => get<FolderGroup[]>('/folders')
export const getPhotosOfFolder = (path: string) =>
  get<Photo[]>(`/photos?folder=${encodeURIComponent(path)}`)
export const getMapPhotos = () => get<MapPhoto[]>('/map')
/** Latest first. */
export const getPhotosOfMap = (photos: number[]) => post<Photo[]>('/map/photos', { photos })
export const getProblems = () => get<Problem[]>('/problems')
export const getDuplicates = () => get<Duplicates>('/duplicates')
export const getCopies = (hash: string) => get<PhotoCopy[]>(`/duplicates/${hash}`)
export const getFileDetails = (hash: string) => get<FileDetails>(`/files/${hash}`)
export const getDiskFolders = (path: string | null) =>
  get<DiskFolders>(path === null ? '/disk-folders' : `/disk-folders?path=${encodeURIComponent(path)}`)

export const getLibraryFolders = (path: string) =>
  get<LibraryFolders>(`/library-folders?path=${encodeURIComponent(path)}`)
export const checkMove = (folder: string, photos: number[]) =>
  post<MoveCheck>('/moves/check', { folder, photos })
export const movePhotos = (folder: string, photos: PhotoToMove[]) =>
  post<MoveResult>('/moves', { folder, photos })

/** Latest first; `before` gives the events older than those. */
export function getHistory(before: HistoryCursor = {}) {
  const query = new URLSearchParams()
  if (before.move !== undefined) query.set('before', String(before.move))
  if (before.import !== undefined) query.set('before_import', String(before.import))
  if (before.correction !== undefined) query.set('before_correction', String(before.correction))
  return get<HistoryEvent[]>(`/history?${query}`)
}
export const getImportedFiles = (id: number) => get<ImportedFile[]>(`/history/imports/${id}`)
export const getOperation = (id: number) => get<HistoryEntry[]>(`/history/${id}`)
export const undoOperation = (id: number) => post<UndoResult>(`/history/${id}/undo`)

export const getImport = () => get<ImportStatus>('/import')
/** Changes nothing: says what is new in these folders. */
export const analyseSources = (sources: string[]) => send('POST', '/import/analysis', { sources })
/** Copies what the latest analysis found new. */
export const getPhones = () => get<PluggedPhone[]>('/import/phones')
export const getPhoneCard = (phone: string) =>
  get<PhoneCard>(`/import/phones/${encodeURIComponent(phone)}`)
/** Looks for what is new on this phone. Copies nothing. */
export const analysePhone = (phone: string) => send('POST', '/import/phones/analysis', { phone })
export const startCopy = () => send('POST', '/import/copy')
export const stopImport = () => send('POST', '/import/stop')
/** Closes the latest result. */
export const forgetImport = () => send('DELETE', '/import')

export const getFaces = () => get<FaceStatus>('/faces')
export const startFaceAnalysis = () => send('POST', '/faces/analysis')
export const stopFaceAnalysis = () => send('POST', '/faces/analysis/stop')
/** The largest first. */
export const getFaceGroups = () => get<FaceGroup[]>('/faces/groups')
/** Latest first. */
export const getPhotosOfGroup = (group: number) => get<Photo[]>(`/faces/groups/${group}`)
/** An empty name takes it away. */
export const renameGroup = (group: number, name: string) =>
  send('PUT', `/faces/groups/${group}/name`, { name })
/** From left to right. */
export const getPeople = (photo: Photo) => get<Person[]>(`/faces/photos/${photo.hash}`)

/** The faces of this group go to the other one, which keeps its name. */
export const joinGroup = (group: number, into: number) =>
  send('POST', `/faces/groups/${group}/join`, { into })

/** These photos do not show the person of the group. With a name, they go to the
    group of that name; without, each face is then alone. */
export const takeOutOfGroup = (group: number, photos: Photo[], name: string | null) =>
  send('POST', `/faces/groups/${group}/remove`, { photos: photos.map(({ hash }) => hash), name })
export const getLatestCorrection = () => get<Correction | null>('/faces/corrections/latest')
/** Only the latest can be undone, then the one before. */
export const undoCorrection = (id: number) => send('POST', `/faces/corrections/${id}/undo`)

export const getStorage = () => get<Storage>('/storage')
export const chooseLibrary = (path: string) => send('PUT', '/library', { path })
export const startScan = () => send('POST', '/scan')
export const stopScan = () => send('POST', '/scan/stop')

export const thumbnailUrl = (photo: { hash: string }) => `/api/thumbnails/${photo.hash}`
export const originalUrl = (photo: Photo) => `/api/originals/${photo.hash}`
export const videoUrl = (video: Photo) => `/api/videos/${video.hash}`
export const portraitUrl = ({ photo, frame: { left, top, width, height } }: Portrait) =>
  `/api/faces/portraits/${photo}?left=${left}&top=${top}&width=${width}&height=${height}`
/** Fails, with a message to show, if the server cannot read the video. */
export const checkVideo = (video: Photo) =>
  send('GET', `/videos/${video.hash}`, undefined, { Range: 'bytes=0-0' })
