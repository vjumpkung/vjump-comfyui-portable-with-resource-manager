import { createRoot } from 'react-dom/client'
import ModelViewer from '@/features/gallery/model-viewer'
import type { GalleryEntryDto } from '@/shared/ipc/gateway'
import { gateway } from './viewer-media'

const root = createRoot(document.getElementById('viewer')!)
async function show() {
  const response = await fetch('/entry.json')
  const { entry, error } = (await response.json()) as { entry: GalleryEntryDto; error: string }
  const failed = () => root.render(<p>{error}</p>)
  const src = gateway.galleryPreviewUrl(entry.location, entry.revision)
  if (entry.media === 'model3d') root.render(<ModelViewer entry={entry} onError={failed} />)
  else if (entry.media === 'video') root.render(<video controls src={src} onError={failed} />)
  else if (entry.media === 'audio') root.render(<audio controls src={src} onError={failed} />)
  else failed()
}
void show().catch(() => root.render(<p>⚠</p>))
