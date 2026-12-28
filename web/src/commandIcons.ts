/**
 * Tessera icons for the Sheet engine's commands that kit-editor's rules cannot read (they draw
 * the neutral command mark otherwise): its own vocabulary, by command id. Registered once, when the
 * editor loads (`main.tsx`); ribbons and menus built from engine commands draw them.
 */
import { registerCommandIcons } from '@kition/base/editor'
import { EraserIcon, Grid2x2Icon, LassoIcon, ListChecksIcon, PencilIcon, RotateCwIcon, SwatchBookIcon, TableCellsSplitIcon, TablePropertiesIcon, TextAlignJustifyIcon, UnderlineIcon } from '@kition/tessera/icons/react'

registerCommandIcons({
  "ink.eraser": EraserIcon,
  "ink.lasso": LassoIcon,
  "format.borders": Grid2x2Icon,
  "conditionalFormat.apply": SwatchBookIcon,
  "format.doubleUnderline": UnderlineIcon,
  "format.drawBorder": PencilIcon,
  "format.set": TablePropertiesIcon,
  "format.justify": TextAlignJustifyIcon,
  "conditionalFormat.manageRules": ListChecksIcon,
  "format.orientation": RotateCwIcon,
  "cell.unmerge": TableCellsSplitIcon,
})
