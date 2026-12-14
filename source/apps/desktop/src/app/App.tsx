import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useBack } from "../shared/useBack";
import {
  api,
  type ArticleView,
  type IdentityInfo,
  type NetworkView,
  type StorageView,
  type Template,
  type WorldInfo,
} from "../api/client";
import { MainMenu } from "./MainMenu";
import { FAST_MS, pace, SLOW_MS } from "./live";
import { HeaderBar } from "./HeaderBar";
import { AssistantGate } from "./AssistantGate";
import { HeaderSlot } from "./HeaderTools";
import { ArticleArea } from "../features/wiki/Article";
import { FindBar } from "../shared/ui/FindBar";
import { WhoIsHere } from "./WhoIsHere";
import { QuickOpen } from "../shared/ui/QuickOpen";
import { KeysDialog } from "../shared/ui/KeysDialog";
import { FoxLoader } from "../shared/ui/FoxLoader";
import { WorldOverview, type Place } from "../features/worlds/WorldOverview";
import { Options } from "../features/settings/Options";
import { StorageSetup } from "../features/settings/Storage";
import { findType, pageOwner, articleById } from "../shared/types";
import { takeCovers } from "../shared/Links";
import { WorldReader } from "../api/worldReader";
import { NavBar } from "../features/navigation/NavBar";
import { type WorldData, WorldDataContext } from "../features/worlds/WorldData";
import { LinkPreview } from "../features/wiki/LinkPreview";
import { DiceTray } from "../features/dice/DiceTray";
import { announce, isMainWindow, onWorldChanged, resumeOnlineWorld, suspendOnlineWorld } from "../api/changes";
import { wantsApart } from "../shared/apart";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "../shared/ui/Icons";

/** How many places the trail in the header bar keeps. */
const TRAIL = 10;

const samePlace = (a: Place, b: Place) =>
  a.kind === b.kind &&
  (a.kind === "types" || (a.kind === "list" && b.kind === "list" && a.articleType === b.articleType) || (a.kind === "article" && b.kind === "article" && a.id === b.id));

/** Below this — a phone — the outline lies over the page instead of beside it. */
const NAV_BESIDE = "(min-width: 1000px)";

/**
 * Whether the outline on the left stands open. Beside the page it is this
 * device's choice and stays; over the page — a phone — it opens when asked
 * and closes once one goes somewhere.
 */
function useNavShown(): { shown: boolean; beside: boolean; toggle: () => void; went: () => void } {
  const [beside, setBeside] = useState(() => window.matchMedia(NAV_BESIDE).matches);
  useEffect(() => {
    const query = window.matchMedia(NAV_BESIDE);
    const changed = () => setBeside(query.matches);
    query.addEventListener("change", changed);
    return () => query.removeEventListener("change", changed);
  }, []);
  const [kept, setKept] = useState(() => {
    try {
      return localStorage.getItem("nav:shown") !== "0";
    } catch {
      return true;
    }
  });
  const [over, setOver] = useState(false);
  // Over the page, a click beside it closes it.
  useEffect(() => {
    if (beside || !over) return;
    const click = (e: MouseEvent) => {
      const at = e.target as Element;
      if (!at.closest(".nav-bar, .nav-toggle, .side-panel")) setOver(false);
    };
    document.addEventListener("mousedown", click);
    return () => document.removeEventListener("mousedown", click);
  }, [beside, over]);
  const toggle = () => {
    if (!beside) {
      setOver((o) => !o);
      return;
    }
    setKept((was) => {
      try {
        localStorage.setItem("nav:shown", was ? "0" : "1");
      } catch {
        // Not remembered — it opens and closes all the same.
      }
      return !was;
    });
  };
  return { shown: beside ? kept : over, beside, toggle, went: () => setOver(false) };
}

const LAST_WORLD = "world:last";
function lastWorld(): string | null {
  try {
    return localStorage.getItem(LAST_WORLD);
  } catch {
    return null;
  }
}
function keepLastWorld(id: string | null) {
  try {
    if (id) localStorage.setItem(LAST_WORLD, id);
    else localStorage.removeItem(LAST_WORLD);
  } catch {
    // Not remembered — the app starts on the main menu.
  }
}

export default function App() {
  const [storage, setStorage] = useState<StorageView | null>(null);
  const [me, setMe] = useState<IdentityInfo | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [worlds, setWorlds] = useState<WorldInfo[]>([]);
  const [openWorld, setOpenWorld] = useState<string | null>(null);
  const [templates, setTemplates] = useState<Template[]>([]);
  const [articles, setArticles] = useState<ArticleView[]>([]);
  /** The world `articles` were read for — none: being read. */
  const [viewed, setViewed] = useState<string | null>(null);
  const [preview, setPreview] = useState<string[] | null>(null);
  // The world as this window reads it — see `WorldReader` — and whether texts are still to come.
  const reading = useRef<{ world: string; preview: string; reader: WorldReader } | null>(null);
  const [texting, setTexting] = useState(false);
  const [options, setOptions] = useState(false);
  const [network, setNetwork] = useState<NetworkView | null>(null);
  const [where, setPlace] = useState<Place>({ kind: "types" });
  const [newType, setNewType] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  /** How far opening a world is, 0 to 1. */
  const [loading, setLoading] = useState(0);
  // The world the fox builds for: he finishes it before he goes, while the
  // world opens beneath him.
  const [building, setBuilding] = useState<string | null>(null);
  /** A world this app is moving right now, and how far it is. */
  const [movingWorld, setMovingWorld] = useState<{ world: string; name: string; share: number | null } | null>(null);
  /** What `enter` read already — the next loading of it is spared. */
  const preloaded = useRef<{ world: string; templates: boolean; view: boolean } | null>(null);
  const [blocked, setBlocked] = useState<{ world: string; error: string } | null>(null);
  // Loading from or sending to a server, as far as it is — told by the native side.
  const [transfer, setTransfer] = useState<Transfer | null>(null);
  useEffect(() => {
    const stop = listen<Transfer>("online-progress", (e) => setTransfer(e.payload.total > 0 ? e.payload : null));
    return () => void stop.then((un) => un());
  }, []);
  // A world this app moves: closed meanwhile, the fox shows how far.
  useEffect(() => {
    const moved = (event: Event) => {
      const { world, name, on } = (event as CustomEvent<{ world: string; name: string; on: boolean }>).detail;
      setMovingWorld(on ? { world, name, share: null } : null);
      // Moved: opened anew where it lies now.
      if (!on && currentWorld.current === world) void enterRef.current(world);
    };
    window.addEventListener("world-moving", moved);
    const stop = listen<[string, number, number]>("copy-progress", (e) => {
      const [, done, total] = e.payload;
      setMovingWorld((m) => (m && total > 0 ? { ...m, share: done / total } : m));
    });
    return () => {
      window.removeEventListener("world-moving", moved);
      void stop.then((un) => un());
    };
  }, []);
  const openingRequest = useRef(0);
  const currentWorld = useRef(openWorld);
  currentWorld.current = openWorld;
  const openingWorld = useRef<string | null>(null);
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const nav = useNavShown();

  const report = useCallback((e: unknown) => setError(String(e)), []);
  /** Reads a world for this window anew — `first` whole before it is shown. */
  const readWorld = useCallback(
    (world: string, previewAs: string[] | null, first: string[] = []) => {
      reading.current?.reader.stop();
      const reader: WorldReader = new WorldReader(
        world,
        previewAs,
        (all, loading) => {
          if (reading.current?.reader !== reader) return;
          setArticles(takeCovers(all));
          setViewed(world);
          setTexting(loading);
        },
        report,
      );
      reading.current = { world, preview: JSON.stringify(previewAs), reader };
      return reader.start(first);
    },
    [report],
  );
  const enterRef = useRef<(id: string) => Promise<void>>(async () => {});
  const enter = useCallback(async (id: string) => {
    const request = ++openingRequest.current;
    openingWorld.current = id;
    setOpening(id);
    setBuilding(id);
    setLoading(0.06);
    try {
      const connected = await api.worldConnect(id);
      if (request !== openingRequest.current) {
        void api.worldDisconnect(id).catch(() => {});
        return;
      }
      setLoading(0.3);
      // Everything the first page needs, while the fox still holds his die:
      // the world is there at once once it opens, not loaded again.
      // The index and the home page whole; the rest of the texts after.
      const [types] = await Promise.all([
        api.templatesLoad(id).then((t) => (setLoading((n) => Math.max(n, 0.45)), t)),
        readWorld(id, null, connected.home ? [connected.home] : []),
      ]);
      if (request !== openingRequest.current) return;
      setLoading(1);
      setTemplates(types);
      preloaded.current = { world: id, templates: true, view: true };
      setWorlds((old) => [...old.filter((w) => w.id !== id), connected]);
      setBlocked(null);
      setError(null);
      setOpenWorld(id);
    } catch (error) {
      if (request === openingRequest.current) {
        setBuilding(null);
        report(error);
      }
    } finally {
      if (request === openingRequest.current) {
        openingWorld.current = null;
        setOpening(null);
      }
    }
  }, [report, readWorld]);
  enterRef.current = enter;

  useEffect(() => {
    const unavailable = (detail: { world: string; error: string }) => {
      suspendOnlineWorld(detail.world);
      if (detail.world === currentWorld.current || detail.world === openingWorld.current) setBlocked(detail);
    };
    // Its server answers again: the world goes on where it was.
    const available = (detail: { world: string }) => {
      resumeOnlineWorld(detail.world);
      setBlocked((b) => (b?.world === detail.world ? null : b));
      if (detail.world === currentWorld.current) setFresh((n) => n + 1);
    };
    const local = (event: Event) => unavailable((event as CustomEvent<{ world: string; error: string }>).detail);
    window.addEventListener("online-unavailable", local);
    let disposed = false;
    let stop: (() => void) | undefined;
    let stopAvailable: (() => void) | undefined;
    listen<{ world: string; error: string }>("online-unavailable", (event) => unavailable(event.payload))
      .then((unlisten) => { if (disposed) unlisten(); else stop = unlisten; }).catch(() => {});
    listen<{ world: string }>("online-available", (event) => available(event.payload))
      .then((unlisten) => { if (disposed) unlisten(); else stopAvailable = unlisten; }).catch(() => {});
    return () => { disposed = true; stop?.(); stopAvailable?.(); window.removeEventListener("online-unavailable", local); };
  }, []);
  const world = useMemo(
    () => worlds.find((w) => w.id === openWorld) ?? null,
    [worlds, openWorld],
  );

  const loadIdentity = useCallback(
    () => api.identityStatus().then(setMe).catch(report),
    [report],
  );

  // First where the data lies — only then who one is.
  useEffect(() => {
    api.storageStatus().then(setStorage).catch(report);
  }, [report]);
  const stored = storage?.state === "ready";
  useEffect(() => {
    if (stored) void loadIdentity().finally(() => setLoaded(true));
  }, [stored, loadIdentity]);

  const loadWorlds = useCallback(async () => {
    try {
      // Asked every round: only what changed may draw the app anew — with
      // thousands of documents a needless round is felt while typing.
      const next = await api.worldsList();
      setWorlds((old) => (JSON.stringify(old) === JSON.stringify(next) ? old : next));
    } catch (e) {
      report(e);
    }
  }, [report]);

  useEffect(() => {
    if (me) void loadWorlds();
  }, [me, loadWorlds]);

  const loadNetwork = useCallback(
    () => api.networkSettings().then(setNetwork).catch(report),
    [report],
  );
  useEffect(() => {
    if (me) void loadNetwork();
  }, [me, loadNetwork]);

  // Keep the network going whenever a profile is open: the local network,
  // and those met through shared folders.
  const [fresh, setFresh] = useState(0);
  const keeping = !!me;
  // Others can be here over the local network, the internet or a server.
  useEffect(() => {
    pace.network = !!network?.running;
  }, [network?.running]);
  useEffect(() => {
    // One window keeps the network going — the main one; the others hear from it.
    if (!keeping || !isMainWindow) return;
    let gone = false;
    let timer: ReturnType<typeof setTimeout>;
    const round = async () => {
      try {
        const r = await api.networkSync();
        if (openWorld && r.moved.includes(openWorld)) {
          await loadWorlds();
          void enter(openWorld);
        } else if (openWorld && r.updated.includes(openWorld)) setFresh((n) => n + 1);
        for (const w of r.updated) announce(w);
      } catch {
        // The next round tries again.
      }
      void loadWorlds();
      // Writing together, one wants to see it almost as it is typed.
      if (!gone) timer = setTimeout(() => void round(), pace.together ? FAST_MS : SLOW_MS);
    };
    void round();
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [network?.enabled, keeping, openWorld, loadWorlds, enter]);

  const loadTemplates = useCallback(async () => {
    if (!openWorld) return;
    if (preloaded.current?.world === openWorld && preloaded.current.templates) {
      preloaded.current.templates = false;
      return;
    }
    try {
      setTemplates(await api.templatesLoad(openWorld));
    } catch (e) {
      report(e);
    }
  }, [openWorld, report]);

  useEffect(() => {
    void loadTemplates();
  }, [loadTemplates, fresh]);

  // What another window changed in this world, this one loads again.
  useEffect(() => {
    if (!openWorld) return;
    return onWorldChanged(openWorld, () => {
      setFresh((n) => n + 1);
      void loadWorlds();
    });
  }, [openWorld, loadWorlds]);

  // What the browser brings into the open world shows without leaving it —
  // during a long import every two seconds, not with each document.
  useEffect(() => {
    if (!openWorld) return;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const stop = listen<{ world: string }>("browser-imported", (e) => {
      if (e.payload.world !== openWorld || timer) return;
      timer = setTimeout(() => {
        timer = null;
        setFresh((n) => n + 1);
        void loadWorlds();
      }, 2000);
    });
    return () => {
      if (timer) clearTimeout(timer);
      void stop.then((un) => un());
    };
  }, [openWorld, loadWorlds]);

  // A window opened apart starts in its world, at its place.
  const startAt = useMemo(() => {
    const q = new URLSearchParams(location.search);
    const at = q.get("world");
    if (!at) return null;
    let place: Place | null = null;
    try {
      place = JSON.parse(q.get("place") ?? "null") as Place | null;
    } catch {
      place = null;
    }
    return { world: at, place, part: q.get("part") };
  }, []);
  const [started, setStarted] = useState(false);
  useEffect(() => {
    if (!startAt || started || !worlds.some((w) => w.id === startAt.world)) return;
    setStarted(true);
    void enter(startAt.world);
    if (startAt.place) setPlace(startAt.place);
  }, [startAt, started, worlds, enter]);
  // The app opens where it was left: in the world open last, on this device.
  useEffect(() => {
    if (startAt || started || worlds.length === 0) return;
    setStarted(true);
    const last = lastWorld();
    if (last && worlds.some((w) => w.id === last)) void enter(last);
  }, [startAt, started, worlds, enter]);
  // Not while one opens: closed meanwhile, the app opens it again next time.
  useEffect(() => {
    if (!startAt && started && !opening) keepLastWorld(openWorld);
  }, [startAt, started, openWorld, opening]);
  // … and at a part of it, once that stands there.
  const [scrolled, setScrolled] = useState(false);
  useEffect(() => {
    if (!startAt?.part || scrolled || articles.length === 0) return;
    const timer = setTimeout(() => {
      const title = [...document.querySelectorAll(".block-title")].find((t) => t.textContent?.trim() === startAt.part);
      const block = title?.closest(".block");
      if (!block) return;
      setScrolled(true);
      block.scrollIntoView({ block: "start" });
      block.classList.add("flash");
    }, 400);
    return () => clearTimeout(timer);
  }, [startAt, scrolled, articles]);

  const previewNow = useRef(preview);
  previewNow.current = preview;
  // Read once for the world; after that only what changed. A preview reads
  // the world anew, as the player would.
  const loadView = useCallback(async () => {
    if (!openWorld) return;
    if (preloaded.current?.world === openWorld && preloaded.current.view && !previewNow.current) {
      preloaded.current.view = false;
      return;
    }
    const previewAs = previewNow.current ?? null;
    try {
      const now = reading.current;
      if (now?.world === openWorld && now.preview === JSON.stringify(previewAs)) await now.reader.sync();
      else await readWorld(openWorld, previewAs, where.kind === "article" ? [where.id] : []);
    } catch (e) {
      report(e);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openWorld, preview, report, readWorld]);

  useEffect(() => {
    void loadView();
  }, [loadView, fresh]);

  // Every page one goes to shows the world as it is now — whoever changed
  // it, wherever: what changed since the last reading comes along.
  useEffect(() => {
    const now = reading.current;
    if (now?.world === openWorld) now.reader.sync().catch(report);
  }, [where, openWorld, report]);

  /**
   * Where one stands. A page is an article like any other, but it stands
   * where its owner stands: the world's page is the world, a type's page the
   * type. So a link to it and a click on the type lead to the same place.
   */
  const place = useMemo((): Place => {
    if (where.kind !== "article" || !world) return where;
    const a = articleById(articles, where.id);
    const owner = a && pageOwner(templates, world.home, a);
    if (owner?.kind === "world") return { kind: "types" };
    if (owner?.kind === "type") return { kind: "list", articleType: owner.type.id };
    return where;
  }, [where, world, articles, templates]);

  /**
   * The way one came, for the header bar: every place in the order it was
   * reached. Coming back to one cuts off what followed it, so the trail never
   * loops; the oldest fall off at the front.
   */
  const [trail, setTrail] = useState<Place[]>([]);
  // Where Back came from, for Forward — forgotten once one goes elsewhere.
  const ahead = useRef<Place[]>([]);
  const stepping = useRef(false);
  useEffect(() => {
    if (!stepping.current) ahead.current = [];
    stepping.current = false;
  }, [place]);
  useEffect(() => {
    if (!world) return;
    setTrail((was) => {
      const at = was.findIndex((p) => samePlace(p, place));
      if (at >= 0) return at === was.length - 1 ? was : was.slice(0, at + 1);
      return [...was, place].slice(-TRAIL);
    });
  }, [world, place]);

  const crumbs = useMemo(() => {
    if (!world) return [];
    const path: { label: string; icon?: string; onClick?: () => void }[] = [];
    const shown = trail.filter((p) => p.kind !== "article" || !!articleById(articles, p.id));
    shown.forEach((p, i) => {
      const last = i === shown.length - 1 && !newType;
      const onClick = last ? undefined : () => setPlace(p);
      if (p.kind === "types") path.push({ label: world.name, icon: world.icon, onClick });
      else if (p.kind === "list") {
        const t = findType(templates, p.articleType);
        path.push({ label: t?.name ?? p.articleType, icon: t?.icon, onClick });
      } else path.push({ label: articleById(articles, p.id)?.name ?? "???", onClick });
    });
    if (newType) path.push({ label: "New" });
    return path;
  }, [world, trail, templates, articles, newType]);

  /** A place in a window of its own — titled by what it shows. */
  const openApart = useCallback(
    (p: Place, part?: string) => {
      if (!openWorld) return;
      const title =
        p.kind === "article" ? articleById(articles, p.id)?.name : p.kind === "list" ? findType(templates, p.articleType)?.name : world?.name;
      api.windowOpen(openWorld, p, title ?? "", part).catch(report);
    },
    [openWorld, articles, templates, world, report],
  );
  /** Where a click leads: here — or, with Ctrl or the middle button, apart. */
  const go = useCallback((p: Place) => (wantsApart() ? openApart(p) : setPlace(p)), [openApart]);

  // A phone's Back: first what lies over the world, then out of it.
  useBack(!!openWorld, () => leave());
  useBack(options, () => setOptions(false));
  useBack(!!openWorld && nav.shown && !nav.beside, nav.went);

  const leave = () => {
    const disconnect = openingWorld.current ?? openWorld;
    ++openingRequest.current;
    openingWorld.current = null;
    setOpening(null);
    setBuilding(null);
    setBlocked(null);
    if (disconnect) void api.worldDisconnect(disconnect).catch(() => {});
    reading.current?.reader.stop();
    reading.current = null;
    setTexting(false);
    setOpenWorld(null);
    setPreview(null);
    setOptions(false);
    setArticles([]);
    setViewed(null);
    setTemplates([]);
    setPlace({ kind: "types" });
    setTrail([]);
    setNewType(null);
  };

  /**
   * The back button goes the way one came. Where the trail begins, it goes
   * up the outline, not straight out of the world.
   */
  const back = () => {
    if (newType) {
      setNewType(null);
      return;
    }
    if (trail.length > 1) {
      stepping.current = true;
      ahead.current.push(place);
      setPlace(trail[trail.length - 2]);
      return;
    }
    // Up the outline: the step up starts the trail anew — kept, Back would
    // lead down again to where one was, and up and down for ever.
    const up = (p: Place) => {
      setTrail([p]);
      setPlace(p);
    };
    if (place.kind === "article") {
      const found = articleById(articles, place.id);
      up(found?.articleType ? { kind: "list", articleType: found.articleType } : { kind: "types" });
      return;
    }
    if (place.kind === "list") {
      up({ kind: "types" });
      return;
    }
    leave();
  };
  /** Forward: where Back came from. */
  const forward = () => {
    const p = ahead.current.pop();
    if (!p) return;
    stepping.current = true;
    setPlace(p);
  };
  // Alt+← and Alt+→, and the mouse's side buttons — in a world, not out of it.
  const steps = useRef({ back, forward, inWorld: !!world });
  steps.current = { back, forward, inWorld: !!world };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!e.altKey || e.ctrlKey || e.metaKey || !steps.current.inWorld) return;
      if (e.key === "ArrowLeft") (e.preventDefault(), steps.current.back());
      if (e.key === "ArrowRight") (e.preventDefault(), steps.current.forward());
    };
    const mouse = (e: MouseEvent) => {
      if (!steps.current.inWorld) return;
      if (e.button === 3) (e.preventDefault(), steps.current.back());
      if (e.button === 4) (e.preventDefault(), steps.current.forward());
    };
    document.addEventListener("keydown", key);
    document.addEventListener("mouseup", mouse);
    return () => {
      document.removeEventListener("keydown", key);
      document.removeEventListener("mouseup", mouse);
    };
  }, []);

  // One value while nothing in it changed: every page part reading it is
  // drawn anew only then — not with each progress note or network round.
  const previewing = preview !== null;
  const worldData = useMemo(
    (): WorldData | null =>
      world && {
        world,
        templates,
        articles,
        onPlace: go,
        onChanged: () => void loadView(),
        want: (id: string) => reading.current?.reader.want(id),
        loading: texting,
        onError: report,
        onApart: openApart,
        onTemplates: setTemplates,
        onNew: (t: string) => {
          setOptions(false);
          setNewType(t);
        },
        previewing,
      },
    [world, templates, articles, go, loadView, texting, report, openApart, previewing],
  );

  if (storage && !stored) return <StorageSetup status={storage} onDone={setStorage} />;
  if (!loaded) return <main className="middle">Loading …</main>;
  if (!me) return <Setup onDone={setMe} onError={report} />;

  return (
    <HeaderSlot.Provider value={tools}>
    {/* The dice belong to the open world — its 🎲 stands in the header bar. */}
    <WorldDice world={world}>
    <div inert={!!blocked || !!opening || !!movingWorld} className={world && nav.shown ? (nav.beside ? "frame with-nav" : "frame nav-over") : "frame"}>
      {/* The header bar stands on every page — the avatar on the far right
          is reachable from everywhere, the back button only where there is
          a way back. */}
      <HeaderBar
        me={me}
        world={world}
        preview={preview}
        onPreview={setPreview}
        onBack={back}
        atStart={!newType && trail.length <= 1 && place.kind === "types"}
        nav={world ? { shown: nav.shown, onToggle: nav.toggle } : undefined}
        onChanged={() => {
          void loadWorlds();
          void loadIdentity();
        }}
        onError={report}
        onOptions={() => setOptions(true)}
        // Requests waiting: this world's, or on the main menu all of them.
        waiting={(world ? [world] : worlds).reduce((n, w) => n + w.requests + (w.leads ? w.waiting : 0), 0)}
        crumbs={crumbs}
        toolsRef={setTools}
        names={{ articles, templates }}
        people={
          world && (
            <WhoIsHere world={world.id} article={place.kind === "article" ? place.id : ""} articles={articles} onOpen={(id) => go({ kind: "article", id })} />
          )
        }
      />

      {error && !blocked && (
        <div className="error" role="alert">
          {error}
          <button className="ghost icon round" title="Close" onClick={() => setError(null)}>
            <Icon name="close" />
          </button>
        </div>
      )}

      {!world ? (
        <MainMenu
          worlds={worlds}
          network={network}
          onOpen={(id) => void enter(id)}
          onChanged={loadWorlds}
          onNetwork={setNetwork}
          onError={report}
        />
      ) : (
        <WorldDataContext.Provider value={worldData}>
        <LinkPreview />
        <FindBar />
        <QuickOpen world={world.id} articles={articles} templates={templates} onPlace={go} />
        {nav.shown && (
          <NavBar
            world={world}
            templates={templates}
            articles={articles}
            place={place}
            onPlace={(p) => {
              setNewType(null);
              nav.went();
              go(p);
            }}
            editable={world.leads && preview === null}
            previewing={preview !== null}
            fresh={fresh}
            onError={report}
          />
        )}
        <main className="world-body">
          {newType ? (
            <ArticleArea
              world={world}
              templates={templates}
              articles={articles}
              articleType={newType}
              key={newType}
              onDone={(id) => {
                setNewType(null);
                if (id) setPlace({ kind: "article", id });
                void loadView();
                void loadWorlds();
              }}
              onCancel={() => setNewType(null)}
              onError={report}
            />
          ) : (
            <WorldOverview
              world={world}
              templates={templates}
              articles={articles}
              loading={viewed !== world.id}
              place={place}
              onPlace={go}
              onNew={setNewType}
              // The templates and worlds too: a page's name is its type's or
              // its world's.
              onChanged={() => {
                void loadView();
                void loadTemplates();
                void loadWorlds();
              }}
              onError={report}
            />
          )}
        </main>
        </WorldDataContext.Provider>
      )}

      {options && (
        // The world's documents for what options show of them — a calendar's preview.
        <WorldDataContext.Provider value={worldData}>
        <Options
          world={world}
          me={me}
          templates={templates}
          articles={articles}
          onChanged={setTemplates}
          onArticlesChanged={() => void loadView()}
          onWorldChanged={loadWorlds}
          onOpen={(id) => {
            setOptions(false);
            setNewType(null);
            setPlace({ kind: "article", id });
            void loadTemplates();
          }}
          onNetworkChanged={setNetwork}
          onLeave={world ? leave : undefined}
          onStorageChanged={() => {
            // Other folders: perhaps another profile, other worlds.
            setOpenWorld(null);
            void loadIdentity();
            void loadWorlds();
            void loadNetwork();
          }}
          onClose={() => {
            setOptions(false);
            void loadTemplates();
            void loadNetwork();
          }}
          onError={report}
        />
        </WorldDataContext.Provider>
      )}
    </div>
    </WorldDice>
    {/* Outside the world's dice: opening a world puts them around the
        page — what stands over it stays, the fox goes on building. */}
    {transfer && !opening && transfer.world === openWorld && <div className="transfer-note" role="status">{transferText(transfer)}</div>}
    {/* Outside the frame, which may be inert: a program asking in is always answerable. */}
    <AssistantGate onError={report} />
    {movingWorld && <div className="dialog-backdrop online-status" role="alertdialog" aria-modal="true" aria-label="Moving the world">
      <FoxLoader progress={movingWorld.share} label={`Moving ${movingWorld.name} …`} detail={movingWorld.share === null ? "Closed meanwhile; nobody works in it." : undefined} />
    </div>}
    {!movingWorld && (opening || building) && <div className="dialog-backdrop online-status" role="alertdialog" aria-modal="true" aria-label="Opening the world">
      <FoxLoader
        key={opening ?? building ?? ""}
        progress={opening ? loading : 1}
        label={`Opening ${worlds.find((w) => w.id === (opening ?? building))?.name ?? "the world"} …`}
        onBuilt={() => setBuilding(null)}
      />
      <button className="ghost compact fox-leave" onClick={leave}>Back to worlds</button>
    </div>}
    {!movingWorld && !opening && blocked && (blocked.error.includes("[moving]") ? (
      <div className="dialog-backdrop online-status" role="alertdialog" aria-modal="true" aria-label="The world is moving">
        <FoxLoader progress={null} label="The world is moving" detail="Closed until it has arrived." />
        <button className="ghost compact fox-leave" onClick={leave}>Back to worlds</button>
      </div>
    ) : <div className="dialog-backdrop online-status" role="alertdialog" aria-modal="true" aria-labelledby="online-status-title">
      <section className="card narrow">
        <h2 id="online-status-title">Server world unavailable</h2>
        <p>{blocked.error.replace(/^\[online\]\s*/, "")}</p>
        <p>Editing is paused until it answers again.</p>
        <div className="line">
          <button className="primary" onClick={() => void enter(blocked.world)}>Reconnect</button>
          <button onClick={leave}>Back to worlds</button>
        </div>
      </section>
    </div>)}
    </HeaderSlot.Provider>
  );
}

function Setup({
  onDone,
  onError,
}: {
  onDone: (i: IdentityInfo) => void;
  onError: (e: unknown) => void;
}) {
  const [name, setName] = useState("");
  const [restore, setRestore] = useState(false);
  return (
    <main className="middle">
      <div className="card narrow">
        <h1>Your name</h1>
        <p>Others in your worlds see this name. You can change it later.</p>
        <p className="small">
          Been here before, on this or another device?{" "}
          <button className="link-button" onClick={() => setRestore(true)}>
            Restore your profile from a backup
          </button>
        </p>
        {restore && <KeysDialog mode="restore" onClose={() => setRestore(false)} onRestored={onDone} />}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            api.identityCreate(name.trim()).then(onDone).catch(onError);
          }}
        >
          <input
            autoFocus
            aria-label="Your name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="e.g. Marla"
          />
          <button className="primary" type="submit" disabled={!name.trim()}>
            Continue
          </button>
        </form>
      </div>
    </main>
  );
}

/** The open world's dice around everything — none outside a world. */
function WorldDice({ world, children }: { world: WorldInfo | null; children: React.ReactNode }) {
  return world ? (
    <DiceTray key={world.id} world={world}>
      {children}
    </DiceTray>
  ) : (
    <>{children}</>
  );
}

/** Loading from or sending to a server: `done` of `total`. */
type Transfer = { world: string; what: "loading" | "sending"; done: number; total: number };

function transferText(t: Transfer): string {
  const share = Math.min(100, Math.floor((t.done * 100) / t.total));
  return `${t.what === "sending" ? "Sending to the server" : "Loading from the server"} · ${share} %`;
}
