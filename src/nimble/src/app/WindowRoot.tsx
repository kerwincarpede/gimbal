import { lazy, Suspense } from "react";

const BarWindow = lazy(() => import("../bar/BarWindow"));
const DesktopWindows = lazy(() => import("./DesktopWindows"));

export default function WindowRoot({ which }: { which: string | null }) {
  return (
    <Suspense>
      {which === "bar" ? <BarWindow /> : <DesktopWindows which={which} />}
    </Suspense>
  );
}
