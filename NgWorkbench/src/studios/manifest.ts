export interface StudioManifest {
  id: string;
  title: string;
  navLabel: string;
  order: number;
}

export interface StudioRegistry {
  register(manifest: StudioManifest): void;
  list(): StudioManifest[];
  get(id: string): StudioManifest | undefined;
}

export function createStudioRegistry(): StudioRegistry {
  const map = new Map<string, StudioManifest>();
  return {
    register(manifest) {
      if (!manifest.id) throw new Error('studio id required');
      if (map.has(manifest.id)) {
        throw new Error(`duplicate studio id: ${manifest.id}`);
      }
      map.set(manifest.id, manifest);
    },
    list() {
      return [...map.values()].sort((a, b) => a.order - b.order);
    },
    get(id) {
      return map.get(id);
    },
  };
}

export const studios = createStudioRegistry();