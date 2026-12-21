import { Radio as RadioPrimitive } from '@base-ui/react/radio'
import { cn } from '@/shared/lib/utils'
import { RadioGroup as RadioGroupPrimitive } from '@base-ui/react/radio-group'

function RadioGroup({
  className,
  ...props
}: Omit<RadioGroupPrimitive.Props<string>, 'className'> & { className?: string }) {
  return (
    <RadioGroupPrimitive
      data-slot="radio-group"
      className={cn('grid w-full gap-3', className)}
      {...props}
    />
  )
}

function RadioGroupItem({
  className,
  ...props
}: Omit<RadioPrimitive.Root.Props<string>, 'className'> & { className?: string }) {
  return (
    <RadioPrimitive.Root
      nativeButton
      render={<button type="button" />}
      data-slot="radio-group-item"
      className={cn(
        'group/radio-group-item peer relative flex aspect-square size-4 shrink-0 rounded-full border border-input bg-card outline-none after:absolute after:-inset-x-3 after:-inset-y-2 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:aria-checked:border-fill-edge data-checked:border-fill-edge data-checked:bg-primary data-checked:text-primary-foreground',
        className,
      )}
      {...props}
    >
      <RadioPrimitive.Indicator
        data-slot="radio-group-indicator"
        className="flex size-4 items-center justify-center"
      >
        <span className="absolute top-1/2 left-1/2 size-2 -translate-x-1/2 -translate-y-1/2 rounded-full bg-primary-foreground" />
      </RadioPrimitive.Indicator>
    </RadioPrimitive.Root>
  )
}

export { RadioGroup, RadioGroupItem }
