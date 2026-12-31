"use client";

import { useEffect } from "react";
import { watchHomepage } from "@/lib/site-counts";

export function HomepageCounts() {
  useEffect(watchHomepage, []);
  return null;
}
