const idleDelayMs = 500

export function installAutoHideScrollbars() {
  const timers = new Map<Element, number>()

  function onScroll(event: Event) {
    const target = event.target === document ? document.documentElement : event.target
    if (!(target instanceof Element)) return

    const timer = timers.get(target)
    if (timer === undefined) target.setAttribute('data-scrolling', '')
    else window.clearTimeout(timer)

    timers.set(
      target,
      window.setTimeout(() => {
        target.removeAttribute('data-scrolling')
        timers.delete(target)
      }, idleDelayMs),
    )
  }

  // Element scroll events don't bubble. Capture also covers dialogs rendered in portals.
  document.addEventListener('scroll', onScroll, true)
  return () => {
    document.removeEventListener('scroll', onScroll, true)
    for (const [target, timer] of timers) {
      window.clearTimeout(timer)
      target.removeAttribute('data-scrolling')
    }
  }
}
