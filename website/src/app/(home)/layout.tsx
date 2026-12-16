import { HomeLayout } from "fumadocs-ui/layouts/home";
import type { Metadata } from "next";
import { baseOptions } from "@/lib/layout.shared";
import { MobileSearch } from "./mobile-search";

export const metadata: Metadata = {
  title: { absolute: "Kipferl | From Python script to shipped tool" },
  alternates: { canonical: "https://www.kipferl.dev/" },
  description:
    "Try a Python-style script and see how Kipferl packages it as a standalone command. Run the same examples on macOS and Linux.",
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
