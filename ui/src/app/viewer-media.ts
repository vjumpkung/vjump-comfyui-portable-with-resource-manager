import type { GalleryLocationDto } from '@/shared/ipc/gateway'

// The standalone viewer has no IPC bridge. Only its own protocol serves media.
export const gateway = {
  galleryPreviewBase: () => new URL('/', location.href).href,
  galleryPreviewUrl({ area, path }: GalleryLocationDto, revision: string) {
    return (
      gateway.galleryPreviewBase() +
      area +
      '/' +
      path.split('/').map(encodeURIComponent).join('/') +
      '?v=' +
      encodeURIComponent(revision)
    )
  },
}
