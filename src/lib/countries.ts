import countryData from "flag-icons/country.json";

interface CountryRecord {
  code: string;
  name?: string;
  iso?: boolean;
}

export interface Country {
  code: string;
  name: string;
}

const EXTRA = new Set(["un", "eu", "xx"]);

export const countries: Country[] = (countryData as CountryRecord[])
  .filter((country) => country.iso || EXTRA.has(country.code))
  .map((country) => ({
    code: country.code,
    name: country.name ?? country.code.toUpperCase(),
  }))
  .sort((a, b) => a.name.localeCompare(b.name));

export const countryCodes = new Set(countries.map((country) => country.code));

export function countryLabel(code: string): string {
  const normalized = code.toLowerCase();
  return countries.find((country) => country.code === normalized)?.name ?? normalized.toUpperCase();
}

export function isCountryCode(code: string): boolean {
  return countryCodes.has(code.toLowerCase());
}
