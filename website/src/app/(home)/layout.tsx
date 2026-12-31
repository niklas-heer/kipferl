import { HomeLayout } from "fumadocs-ui/layouts/home";
import type { Metadata } from "next";
import { baseOptions } from "@/lib/layout.shared";
import { MobileSearch } from "./mobile-search";

export const metadata: Metadata = {
  title: { absolute: "Kipferl | Turn a Python script into one executable" },
  alternates: { canonical: "https://www.kipferl.dev/" },
  description:
    "Kipferl packs a Python command-line script and its runtime into one small file that people run on macOS or Linux without installing Python.",
};

export default function Layout({ children }: LayoutProps<"/">) {
  const { links, nav } = baseOptions();
  return (
    <HomeLayout
      nav={nav}
      links={links}
      searchToggle={{ components: { sm: <MobileSearch /> } }}
    >
      {children}
    </HomeLayout>
  );
}
